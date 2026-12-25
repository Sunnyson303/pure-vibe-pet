(function () {
  "use strict";

  const tauri = window.__TAURI__ || {};
  const core = tauri.core || {};
  const eventApi = tauri.event || {};
  const windowApi = tauri.window || {};

  function invoke(command, args) {
    if (!core.invoke) {
      return Promise.reject(new Error("Tauri IPC 不可用"));
    }
    return core.invoke(command, args);
  }

  function listen(event, handler) {
    if (!eventApi.listen) return Promise.resolve(function () {});
    return eventApi.listen(event, handler);
  }

  function currentWindow() {
    return windowApi.getCurrentWindow ? windowApi.getCurrentWindow() : null;
  }

  const STATE_KEYS = [
    "sleeping",
    "idle",
    "thinking",
    "working",
    "waiting",
    "done",
    "error",
  ];
  const STATE_LABELS = {
    sleeping: "睡觉",
    idle: "空闲",
    thinking: "思考",
    working: "执行",
    waiting: "等你确认",
    done: "完成",
    error: "出错",
  };
  const STATE_ICONS = {
    sleeping: "z",
    idle: "·",
    thinking: "…",
    working: "▶",
    waiting: "!",
    done: "✓",
    error: "×",
  };
  const SOURCE_LABELS = {
    claude: "Claude Code",
    codex: "Codex",
    swork: "SWork",
    deepseek: "DeepSeek Harness",
  };
  const BUILTINS = [
    { id: "cat", name: "黑猫警长" },
    { id: "kabuta", name: "卡布达" },
    { id: "doraemon", name: "哆啦A梦" },
    { id: "pikachu", name: "皮卡丘" },
    { id: "goku", name: "孙悟空" },
    { id: "buu", name: "胖布欧" },
  ];
  const ANIMS = [
    { id: "sleepy", label: "缓慢呼吸" },
    { id: "breathe", label: "呼吸" },
    { id: "wobble", label: "轻摇" },
    { id: "bounce", label: "弹跳" },
    { id: "jump", label: "跳跃" },
    { id: "pulse", label: "缩放脉冲" },
    { id: "shake", label: "抖动" },
    { id: "float", label: "漂浮" },
    { id: "sway", label: "摇摆" },
    { id: "nod", label: "点头" },
    { id: "spin", label: "旋转" },
  ];
  const DEFAULT_ANIMS = {
    sleeping: "sleepy",
    idle: "breathe",
    thinking: "wobble",
    working: "bounce",
    waiting: "jump",
    done: "pulse",
    error: "shake",
  };

  const imageCache = new Map();

  function builtinName(id) {
    const found = BUILTINS.find(function (pet) { return pet.id === id; });
    return found ? found.name : id;
  }

  function petName(settings, id) {
    if (BUILTINS.some(function (pet) { return pet.id === id; })) {
      return builtinName(id);
    }
    const pet = (settings && settings.pets || []).find(function (entry) {
      return entry.id === id;
    });
    return pet ? pet.name : builtinName("cat");
  }

  function animFor(pet, state) {
    const chosen = pet && pet.anims && pet.anims[state];
    const exists = ANIMS.some(function (anim) { return anim.id === chosen; });
    return exists ? chosen : (DEFAULT_ANIMS[state] || "breathe");
  }

  function loadPetImage(id) {
    if (!imageCache.has(id)) {
      const promise = invoke("get_pet_image", { id: id }).catch(function (error) {
        imageCache.delete(id);
        throw error;
      });
      imageCache.set(id, promise);
    }
    return imageCache.get(id);
  }

  function shadowSvg(opts) {
    const o = opts || {};
    const cy = o.y === undefined ? 112 : o.y;
    const rx = o.rx === undefined ? 31 : o.rx;
    const ry = o.ry === undefined ? 5.6 : o.ry;
    return '<ellipse class="shadow" cx="63" cy="' + cy + '" rx="' + rx +
      '" ry="' + ry + '" fill="#171426" opacity=".17"/>';
  }

  /**
   * Shared eyes for all built-in characters. Every state has a distinct shape.
   * Options let each character choose its own eye colour and placement.
   */
  function eyesSvg(state, options) {
    const o = options || {};
    const x1 = o.x1 === undefined ? 46 : o.x1;
    const x2 = o.x2 === undefined ? 80 : o.x2;
    const y = o.y === undefined ? 53 : o.y;
    const rx = o.rx === undefined ? 10.5 : o.rx;
    const ry = o.ry === undefined ? 12.5 : o.ry;
    const eyeFill = o.eyeFill || "#fffdf4";
    const pupil = o.pupil || "#28242f";
    const glint = o.glint || "#ffffff";
    const stroke = o.eyeStroke || pupil;

    if (state === "sleeping" || state === "done") {
      const up = state === "done";
      const curve = up
        ? "M " + (x1 - rx) + " " + (y + 2) + " Q " + x1 + " " + (y - ry * 0.95) + " " + (x1 + rx) + " " + (y + 2)
        : "M " + (x1 - rx) + " " + (y - 2) + " Q " + x1 + " " + (y + ry * 0.65) + " " + (x1 + rx) + " " + (y - 2);
      const curve2 = curve.replaceAll(String(x1), String(x2));
      return '<g class="eyes eyes-' + state + '">' +
        '<path d="' + curve + '" fill="none" stroke="' + stroke + '" stroke-width="4.4" stroke-linecap="round"/>' +
        '<path d="' + curve2 + '" fill="none" stroke="' + stroke + '" stroke-width="4.4" stroke-linecap="round"/>' +
        '</g>';
    }

    const wide = state === "waiting";
    const focused = state === "working";
    const worried = state === "error";
    const erx = rx * (wide ? 1.09 : focused ? 0.92 : worried ? 0.94 : 1);
    const ery = ry * (wide ? 1.12 : focused ? 0.92 : worried ? 0.9 : 1);
    const dx = state === "thinking" ? -3.1 : worried ? 0 : focused ? 0.6 : 0;
    const dy = state === "thinking" ? -2.4 : worried ? 1.4 : focused ? 0.8 : 0;
    const blink = state === "idle" || state === "thinking" ? " blink" : "";

    function oneEye(cx) {
      let markup = '<g class="eye' + blink + '">';
      if (o.solidEyes) {
        markup += '<ellipse cx="' + cx + '" cy="' + y + '" rx="' + erx + '" ry="' + ery + '" fill="' + eyeFill + '"/>';
        markup += '<ellipse cx="' + (cx + dx - erx * 0.3) + '" cy="' + (y + dy - ery * 0.36) + '" rx="' + (erx * 0.28) + '" ry="' + (ery * 0.24) + '" fill="' + glint + '"/>';
        if (wide) {
          markup += '<circle cx="' + (cx + dx + erx * 0.35) + '" cy="' + (y + dy + ery * 0.25) + '" r="' + Math.max(1.2, erx * 0.16) + '" fill="' + glint + '"/>';
        }
      } else {
        markup += '<ellipse cx="' + cx + '" cy="' + y + '" rx="' + erx + '" ry="' + ery + '" fill="' + eyeFill + '" stroke="' + stroke + '" stroke-width="1.8"/>';
        markup += '<ellipse cx="' + (cx + dx) + '" cy="' + (y + dy) + '" rx="' + (erx * 0.57) + '" ry="' + (ery * 0.69) + '" fill="' + pupil + '"/>';
        markup += '<circle cx="' + (cx + dx - erx * 0.2) + '" cy="' + (y + dy - ery * 0.3) + '" r="' + Math.max(1.5, erx * 0.24) + '" fill="' + glint + '"/>';
        if (wide) {
          markup += '<circle cx="' + (cx + dx + erx * 0.25) + '" cy="' + (y + dy + ery * 0.25) + '" r="' + Math.max(1.1, erx * 0.13) + '" fill="' + glint + '"/>';
        }
      }
      markup += '</g>';
      return markup;
    }

    let brows = "";
    const browColor = o.brow || stroke;
    if (state === "working") {
      brows = '<g class="brows"><path d="M ' + (x1 - rx - 2) + ' ' + (y - ry - 5) + ' L ' + (x1 + rx * 0.65) + ' ' + (y - ry - 1) +
        '" fill="none" stroke="' + browColor + '" stroke-width="3.2" stroke-linecap="round"/>' +
        '<path d="M ' + (x2 + rx + 2) + ' ' + (y - ry - 5) + ' L ' + (x2 - rx * 0.65) + ' ' + (y - ry - 1) +
        '" fill="none" stroke="' + browColor + '" stroke-width="3.2" stroke-linecap="round"/></g>';
    } else if (state === "error") {
      brows = '<g class="brows worried"><path d="M ' + (x1 - rx) + ' ' + (y - ry - 5) + ' Q ' + x1 + ' ' + (y - ry - 9) + ' ' + (x1 + rx * 0.7) + ' ' + (y - ry - 8) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.8" stroke-linecap="round"/>' +
        '<path d="M ' + (x2 + rx) + ' ' + (y - ry - 5) + ' Q ' + x2 + ' ' + (y - ry - 9) + ' ' + (x2 - rx * 0.7) + ' ' + (y - ry - 8) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.8" stroke-linecap="round"/></g>';
    } else if (state === "waiting") {
      brows = '<g class="brows raised"><path d="M ' + (x1 - rx) + ' ' + (y - ry - 4) + ' Q ' + x1 + ' ' + (y - ry - 10) + ' ' + (x1 + rx) + ' ' + (y - ry - 5) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.7" stroke-linecap="round"/>' +
        '<path d="M ' + (x2 - rx) + ' ' + (y - ry - 5) + ' Q ' + x2 + ' ' + (y - ry - 10) + ' ' + (x2 + rx) + ' ' + (y - ry - 4) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.7" stroke-linecap="round"/></g>';
    } else if (state === "thinking") {
      brows = '<g class="brows thinking"><path d="M ' + (x1 - rx) + ' ' + (y - ry - 4) + ' L ' + (x1 + rx * 0.65) + ' ' + (y - ry - 7) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.5" stroke-linecap="round"/>' +
        '<path d="M ' + (x2 - rx * 0.65) + ' ' + (y - ry - 6) + ' L ' + (x2 + rx) + ' ' + (y - ry - 3) +
        '" fill="none" stroke="' + browColor + '" stroke-width="2.5" stroke-linecap="round"/></g>';
    }

    return '<g class="eyes eyes-' + state + '">' + oneEye(x1) + oneEye(x2) + '</g>' + brows;
  }

  function mouthSvg(state, options) {
    const o = options || {};
    const x = o.x === undefined ? 63 : o.x;
    const y = o.y === undefined ? 70 : o.y;
    const stroke = o.stroke || "#28242f";
    const fill = o.fill || "#2b2430";
    const accent = o.accent || "#ef8a9d";
    const line = function (d, width) {
      return '<path d="' + d + '" fill="none" stroke="' + stroke + '" stroke-width="' + (width || 2.8) + '" stroke-linecap="round" stroke-linejoin="round"/>';
    };
    switch (state) {
      case "sleeping":
        return '<ellipse class="mouth" cx="' + x + '" cy="' + y + '" rx="2.2" ry="2.8" fill="' + fill + '"/>';
      case "thinking":
        return line("M " + (x - 5) + " " + y + " Q " + (x - 2) + " " + (y + 2) + " " + x + " " + y + " Q " + (x + 2) + " " + (y - 1) + " " + (x + 5) + " " + (y + 1), 2.5);
      case "working":
        return '<path d="M ' + (x - 8) + ' ' + y + ' Q ' + x + ' ' + (y + 9) + ' ' + (x + 8) + ' ' + y + ' Q ' + x + ' ' + (y + 2) + ' ' + (x - 8) + ' ' + y + ' Z" fill="' + fill + '"/>' +
          line("M " + (x - 8) + " " + y + " Q " + x + " " + (y + 2) + " " + (x + 8) + " " + y, 2.5);
      case "waiting":
        return '<ellipse class="mouth" cx="' + x + '" cy="' + (y + 1) + '" rx="4.6" ry="5.8" fill="' + fill + '"/>' +
          '<ellipse cx="' + x + '" cy="' + (y + 3.5) + '" rx="2.4" ry="2" fill="' + accent + '"/>';
      case "done":
        return '<path d="M ' + (x - 11) + ' ' + y + ' Q ' + x + ' ' + (y + 12) + ' ' + (x + 11) + ' ' + y + ' Q ' + x + ' ' + (y + 5) + ' ' + (x - 11) + ' ' + y + ' Z" fill="' + fill + '"/>' +
          '<path d="M ' + (x - 5) + ' ' + (y + 5) + ' Q ' + x + ' ' + (y + 9) + ' ' + (x + 5) + ' ' + (y + 5) + '" fill="' + accent + '" opacity=".9"/>' +
          line("M " + (x - 11) + " " + y + " Q " + x + " " + (y + 5) + " " + (x + 11) + " " + y, 2.4);
      case "error":
        return line("M " + (x - 7) + " " + (y + 2) + " Q " + (x - 3) + " " + (y - 2) + " " + x + " " + y + " Q " + (x + 3) + " " + (y + 2) + " " + (x + 7) + " " + (y - 1), 2.8);
      default:
        return line("M " + (x - 7) + " " + y + " Q " + x + " " + (y + 6) + " " + (x + 7) + " " + y, 2.9);
    }
  }

  function feetSvg(options) {
    const o = options || {};
    const y = o.y === undefined ? 106 : o.y;
    const fill = o.fill || "#242735";
    const rx = o.rx === undefined ? 10 : o.rx;
    const ry = o.ry === undefined ? 5.4 : o.ry;
    const toe = o.toe || "rgba(255,255,255,.32)";
    return '<g class="feet">' +
      '<ellipse cx="' + (63 - 17) + '" cy="' + y + '" rx="' + rx + '" ry="' + ry + '" fill="' + fill + '"/>' +
      '<ellipse cx="' + (63 + 17) + '" cy="' + y + '" rx="' + rx + '" ry="' + ry + '" fill="' + fill + '"/>' +
      '<path d="M ' + (63 - 22) + ' ' + (y - 1) + ' l 0 3 M ' + (63 - 17) + ' ' + (y - 2) + ' l 0 3 M ' + (63 - 12) + ' ' + (y - 1) + ' l 0 3" stroke="' + toe + '" stroke-width="1.4" stroke-linecap="round"/>' +
      '<path d="M ' + (63 + 12) + ' ' + (y - 1) + ' l 0 3 M ' + (63 + 17) + ' ' + (y - 2) + ' l 0 3 M ' + (63 + 22) + ' ' + (y - 1) + ' l 0 3" stroke="' + toe + '" stroke-width="1.4" stroke-linecap="round"/>' +
      '</g>';
  }

  function starSvg(cx, cy, radius, color, delay) {
    const inner = radius * 0.43;
    const points = [];
    for (let i = 0; i < 10; i++) {
      const angle = -Math.PI / 2 + i * Math.PI / 5;
      const r = i % 2 === 0 ? radius : inner;
      points.push((cx + Math.cos(angle) * r).toFixed(2) + "," + (cy + Math.sin(angle) * r).toFixed(2));
    }
    return '<polygon class="spark" points="' + points.join(" ") + '" fill="' + (color || "#ffd95a") +
      '" style="animation-delay:' + (delay || 0) + 's" stroke="#9b6a19" stroke-width=".7"/>';
  }

  /**
   * Small state props: sleeping Zzz, thinking dots, working keyboard/paws,
   * waiting bang, done stars and the error sweat drop.
   */
  function extrasSvg(state, options) {
    const o = options || {};
    const accent = o.accent || "#fbbf24";
    const ink = o.ink || "#40334d";
    switch (state) {
      case "sleeping":
        return '<g class="zzz" font-family="ui-rounded, Arial Rounded MT Bold, sans-serif" font-weight="900" fill="#fff4c7" stroke="' + ink + '" stroke-width="1.2" paint-order="stroke">' +
          '<text x="87" y="26" font-size="20" style="animation-delay:0s">Z</text>' +
          '<text x="100" y="15" font-size="14" style="animation-delay:.45s">z</text>' +
          '<text x="109" y="7" font-size="9" style="animation-delay:.9s">z</text></g>';
      case "thinking":
        return '<g class="dots">' +
          '<circle class="dot" cx="94" cy="18" r="3.2" fill="' + accent + '" style="animation-delay:0s"/>' +
          '<circle class="dot" cx="104" cy="13" r="4.2" fill="' + accent + '" style="animation-delay:.18s"/>' +
          '<circle class="dot" cx="115" cy="8" r="5" fill="' + accent + '" style="animation-delay:.36s"/></g>';
      case "working":
        return '<g class="keyboard"><rect x="34" y="96" width="58" height="15" rx="5" fill="#34415d" stroke="#161d2e" stroke-width="1.6"/>' +
          '<g fill="#c6d7f5"><rect x="39" y="100" width="5" height="3.5" rx="1"/><rect x="47" y="100" width="5" height="3.5" rx="1"/><rect x="55" y="100" width="5" height="3.5" rx="1"/><rect x="63" y="100" width="5" height="3.5" rx="1"/><rect x="71" y="100" width="5" height="3.5" rx="1"/><rect x="79" y="100" width="5" height="3.5" rx="1"/>' +
          '<rect x="44" y="105.5" width="31" height="3" rx="1.3"/></g>' +
          '<g class="paw paw-left"><ellipse cx="37" cy="96" rx="7.5" ry="6" fill="' + (o.paw || "#f3e9dc") + '" stroke="' + ink + '" stroke-width="1.4"/><circle cx="33.5" cy="94" r="1.3" fill="' + ink + '"/><circle cx="38" cy="93" r="1.3" fill="' + ink + '"/></g>' +
          '<g class="paw paw-right"><ellipse cx="89" cy="96" rx="7.5" ry="6" fill="' + (o.paw || "#f3e9dc") + '" stroke="' + ink + '" stroke-width="1.4"/><circle cx="87" cy="93" r="1.3" fill="' + ink + '"/><circle cx="91.5" cy="94" r="1.3" fill="' + ink + '"/></g></g>';
      case "waiting":
        return '<g class="alert"><circle cx="102" cy="19" r="11.5" fill="#ed4d58" stroke="#fff7ed" stroke-width="2.6"/>' +
          '<path d="M102 12.2 V20" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round"/><circle cx="102" cy="25.4" r="2.1" fill="#fff"/></g>';
      case "done":
        return '<g class="sparkles">' +
          starSvg(102, 18, 8.5, "#ffd94a", 0) +
          starSvg(88, 9, 4.8, "#ff9bb5", 0.25) +
          starSvg(114, 31, 4.2, "#8ee7ff", 0.5) +
          starSvg(20, 25, 4.5, "#ffd94a", 0.35) + '</g>';
      case "error":
        return '<g class="sweat"><path d="M101 17 Q108 27 101 33 Q94 27 101 17 Z" fill="#9ee7ff" stroke="#3a8eb6" stroke-width="1.4"/>' +
          '<path d="M99.5 26 Q98 29 100 30.4" fill="none" stroke="#e8fbff" stroke-width="1.5" stroke-linecap="round"/></g>';
      default:
        return "";
    }
  }

  function svgDefs(prefix, stops) {
    return '<defs><linearGradient id="' + prefix + '-fur" x1="0" y1="0" x2="0.8" y2="1">' +
      '<stop offset="0" stop-color="' + stops[0] + '"/><stop offset="1" stop-color="' + stops[1] + '"/>' +
      '</linearGradient><radialGradient id="' + prefix + '-glow" cx=".35" cy=".28" r=".8">' +
      '<stop offset="0" stop-color="#ffffff" stop-opacity=".34"/><stop offset="1" stop-color="#ffffff" stop-opacity="0"/></radialGradient></defs>';
  }

  function petShell(id, defs, content) {
    return '<svg class="cat vp-pet vp-' + id + '" viewBox="-3 -3 126 126" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">' +
      defs + content + '</svg>';
  }

  function catSvg(state) {
    const fur = "url(#vp-cat-fur)";
    const dark = "#202331";
    let content = shadowSvg() +
      '<path d="M87 90 Q108 90 111 77 Q112 68 104 70" fill="none" stroke="' + dark + '" stroke-width="7" stroke-linecap="round"/>' +
      feetSvg({ fill: "#202331", y: 106 }) +
      // Body and little arms.
      '<ellipse cx="63" cy="92" rx="25" ry="18" fill="' + fur + '"/>' +
      '<ellipse cx="63" cy="96" rx="13" ry="11.5" fill="#f9f3e8" opacity=".96"/>' +
      '<ellipse cx="39" cy="94" rx="7" ry="11" transform="rotate(19 39 94)" fill="' + fur + '"/>' +
      '<ellipse cx="87" cy="94" rx="7" ry="11" transform="rotate(-19 87 94)" fill="' + fur + '"/>' +
      // Ears.
      '<path d="M28 43 L23 12 Q24 9 28 12 L51 30 Z" fill="' + dark + '"/>' +
      '<path d="M98 43 L103 12 Q102 9 98 12 L75 30 Z" fill="' + dark + '"/>' +
      '<path d="M31 34 L29 19 L43 30 Z" fill="#e89cae"/>' +
      '<path d="M95 34 L97 19 L83 30 Z" fill="#e89cae"/>' +
      // Big cat head.
      '<ellipse cx="63" cy="51" rx="41" ry="34" fill="' + fur + '"/>' +
      '<ellipse cx="48" cy="63" rx="18" ry="15" fill="#fbf5e9"/>' +
      '<ellipse cx="78" cy="63" rx="18" ry="15" fill="#fbf5e9"/>' +
      '<ellipse cx="63" cy="55" rx="39" ry="28" fill="url(#vp-cat-glow)"/>' +
      // Whiskers.
      '<g stroke="#f8f2e7" stroke-width="1.8" stroke-linecap="round" opacity=".95">' +
      '<path d="M33 59 L13 55 M32 65 L12 66 M34 71 L15 77 M93 59 L113 55 M94 65 L114 66 M92 71 L111 77"/></g>' +
      // Police cap.
      '<path d="M29 29 Q32 8 63 8 Q94 8 97 29 Z" fill="#161c2b"/>' +
      '<path d="M35 24 Q38 12 63 12 Q88 12 91 24 Z" fill="#27334d" opacity=".85"/>' +
      '<path d="M28 27 Q63 36 98 27 L96 32 Q63 42 30 32 Z" fill="#090f1a"/>' +
      '<path d="M38 29 Q63 35 88 29" fill="none" stroke="#dba842" stroke-width="2.6"/>' +
      '<circle cx="63" cy="21" r="7" fill="#f0c455" stroke="#8e6421" stroke-width="1.4"/>' +
      starSvg(63, 21, 4.6, "#fff1ad", 0).replace('class="spark"', 'class="badge-star"').replace(/ style="[^"]*"/, "") +
      eyesSvg(state, { x1: 45, x2: 81, y: 50, rx: 9.8, ry: 12, eyeFill: "#ffe06b", pupil: "#17151f", eyeStroke: "#1d1c25", brow: "#f7e8af" }) +
      '<path d="M60 59 Q63 61.5 66 59 Q65 65 63 65 Q61 65 60 59 Z" fill="#e9899c"/>' +
      mouthSvg(state, { x: 63, y: 68, stroke: "#3c2a2e", fill: "#3b2632", accent: "#f49bae" }) +
      extrasSvg(state, { accent: "#ffd868", ink: "#4a3854", paw: "#f5ead8" });
    return petShell("cat", svgDefs("vp-cat", ["#3a4054", "#171a27"]), content);
  }

  function kabutaSvg(state) {
    const red = "url(#vp-kabuta-fur)";
    let content = shadowSvg() +
      feetSvg({ fill: "#263855", y: 107, rx: 9.5 }) +
      // Arms and compact body.
      '<ellipse cx="39" cy="93" rx="8" ry="11" transform="rotate(22 39 93)" fill="#d6433d"/>' +
      '<ellipse cx="87" cy="93" rx="8" ry="11" transform="rotate(-22 87 93)" fill="#d6433d"/>' +
      '<rect x="41" y="79" width="44" height="31" rx="15" fill="#2265a0"/>' +
      '<path d="M45 83 Q63 88 81 83" fill="none" stroke="#48a6da" stroke-width="3" stroke-linecap="round"/>' +
      '<circle cx="63" cy="94" r="10.5" fill="#f6c84f" stroke="#8d5918" stroke-width="1.7"/>' +
      starSvg(63, 94, 5.6, "#e84e43", 0).replace('class="spark"', 'class="chest-star"').replace(/ style="[^"]*"/, "") +
      // Beetle horns.
      '<path d="M63 8 L71 24 L67 39 L59 39 L55 24 Z" fill="#ffd45a" stroke="#9e641e" stroke-width="1.6"/>' +
      '<path d="M34 39 L17 22 Q14 19 17 17 L32 27 Z" fill="#f1b93f"/>' +
      '<path d="M92 39 L109 22 Q112 19 109 17 L94 27 Z" fill="#f1b93f"/>' +
      '<circle cx="26" cy="26" r="4" fill="#ffe58f"/>' +
      '<circle cx="100" cy="26" r="4" fill="#ffe58f"/>' +
      // Helmet head.
      '<ellipse cx="63" cy="51" rx="39" ry="33" fill="' + red + '" stroke="#822d2d" stroke-width="2"/>' +
      '<path d="M29 42 Q34 22 60 18" fill="none" stroke="#ff9d86" stroke-width="4" stroke-linecap="round" opacity=".55"/>' +
      '<ellipse cx="63" cy="60" rx="29" ry="22" fill="#f6e4c0" stroke="#a24a42" stroke-width="1.8"/>' +
      '<path d="M37 36 Q52 29 63 32 Q74 29 89 36" fill="none" stroke="#9b2d34" stroke-width="2.2" stroke-linecap="round"/>' +
      eyesSvg(state, { x1: 48, x2: 78, y: 51, rx: 10.2, ry: 11.6, eyeFill: "#8bf4ef", pupil: "#113d5e", eyeStroke: "#17496d", brow: "#7b2632" }) +
      '<path d="M63 54 L60 62 Q63 64 66 62 Z" fill="#f1a541"/>' +
      mouthSvg(state, { x: 63, y: 70, stroke: "#4c2b32", fill: "#442634", accent: "#f57a72" }) +
      '<circle cx="32" cy="65" r="3.2" fill="#ef9b8c" opacity=".7"/><circle cx="94" cy="65" r="3.2" fill="#ef9b8c" opacity=".7"/>' +
      extrasSvg(state, { accent: "#ffd45a", ink: "#42304a", paw: "#e9e2d2" });
    return petShell("kabuta", svgDefs("vp-kabuta", ["#f45f52", "#b72f38"]), content);
  }

  function doraemonSvg(state) {
    const blue = "url(#vp-doraemon-fur)";
    let content = shadowSvg() +
      feetSvg({ fill: "#fbfbf3", y: 107, rx: 11.5, toe: "rgba(40,66,110,.25)" }) +
      '<ellipse cx="63" cy="93" rx="24" ry="19" fill="' + blue + '"/>' +
      '<ellipse cx="63" cy="95" rx="16" ry="15" fill="#fffdf4"/>' +
      '<path d="M50 99 Q63 91 76 99 L76 109 Q63 115 50 109 Z" fill="#d7efff" stroke="#79a9cf" stroke-width="1.5"/>' +
      '<path d="M52 100 Q63 108 74 100" fill="none" stroke="#79a9cf" stroke-width="1.8" stroke-linecap="round"/>' +
      '<ellipse cx="40" cy="92" rx="7" ry="11" transform="rotate(21 40 92)" fill="' + blue + '"/>' +
      '<ellipse cx="86" cy="92" rx="7" ry="11" transform="rotate(-21 86 92)" fill="' + blue + '"/>' +
      '<circle cx="39" cy="101" r="7" fill="#fffdf4" stroke="#83a9c8" stroke-width="1.3"/>' +
      '<circle cx="87" cy="101" r="7" fill="#fffdf4" stroke="#83a9c8" stroke-width="1.3"/>' +
      // Big blue head and white face.
      '<circle cx="63" cy="51" r="39" fill="' + blue + '"/>' +
      '<ellipse cx="63" cy="60" rx="31" ry="28" fill="#fffdf4"/>' +
      '<path d="M30 44 Q33 24 58 16" fill="none" stroke="#94d7ff" stroke-width="4" stroke-linecap="round" opacity=".5"/>' +
      // Eyes, nose, whiskers and classic expression.
      eyesSvg(state, { x1: 51, x2: 75, y: 43, rx: 10, ry: 13.2, eyeFill: "#ffffff", pupil: "#1d2b40", eyeStroke: "#263b54", brow: "#263b54" }) +
      '<circle cx="63" cy="57" r="7" fill="#e94d4d" stroke="#9c2831" stroke-width="1.5"/>' +
      '<ellipse cx="60.5" cy="54.5" rx="2" ry="1.4" fill="#ffd5d5" transform="rotate(-25 60.5 54.5)"/>' +
      '<path d="M63 64 V72 Q63 81 53 80 M63 72 Q63 81 73 80" fill="none" stroke="#2d3140" stroke-width="2.6" stroke-linecap="round"/>' +
      '<g stroke="#46516b" stroke-width="1.6" stroke-linecap="round"><path d="M44 62 L23 57 M43 68 L22 69 M44 74 L25 81 M82 62 L103 57 M83 68 L104 69 M82 74 L101 81"/></g>' +
      // Red collar and golden bell.
      '<path d="M36 86 Q63 95 90 86" fill="none" stroke="#e6404c" stroke-width="6" stroke-linecap="round"/>' +
      '<circle cx="63" cy="91" r="7" fill="#ffd459" stroke="#a66b17" stroke-width="1.6"/>' +
      '<path d="M57 91 H69 M63 94 V98" stroke="#926018" stroke-width="1.5" stroke-linecap="round"/>' +
      extrasSvg(state, { accent: "#ffd45a", ink: "#4a405b", paw: "#fffdf4" });
    return petShell("doraemon", svgDefs("vp-doraemon", ["#55b9ef", "#197fc4"]), content.replace('id="vp-doraemon-glow"', 'id="vp-doraemon-glow"'));
  }

  function pikachuSvg(state) {
    const yellow = "url(#vp-pikachu-fur)";
    let content = shadowSvg() +
      // Lightning tail.
      '<path d="M88 93 L105 84 L100 78 L118 60 L108 72 L112 77 L91 91 Z" fill="#ffd84b" stroke="#9d701e" stroke-width="2.2" stroke-linejoin="round"/>' +
      '<path d="M88 93 L97 88 L99 94 Z" fill="#9a6324"/>' +
      feetSvg({ fill: "#edb735", y: 106, rx: 10.5, toe: "#8b621d" }) +
      '<ellipse cx="63" cy="92" rx="22" ry="18" fill="' + yellow + '" stroke="#a8751c" stroke-width="1.8"/>' +
      '<ellipse cx="42" cy="92" rx="6" ry="10" transform="rotate(22 42 92)" fill="' + yellow + '" stroke="#a8751c" stroke-width="1.5"/>' +
      '<ellipse cx="84" cy="92" rx="6" ry="10" transform="rotate(-22 84 92)" fill="' + yellow + '" stroke="#a8751c" stroke-width="1.5"/>' +
      // Long ears with black tips.
      '<path d="M33 45 L18 7 Q16 4 20 5 L49 29 Z" fill="' + yellow + '" stroke="#96651e" stroke-width="2.2"/>' +
      '<path d="M93 45 L108 7 Q110 4 106 5 L77 29 Z" fill="' + yellow + '" stroke="#96651e" stroke-width="2.2"/>' +
      '<path d="M21 13 L17 6 Q16 4 20 5 L34 14 Z" fill="#272326"/>' +
      '<path d="M105 13 L109 6 Q110 4 106 5 L92 14 Z" fill="#272326"/>' +
      // Round head.
      '<ellipse cx="63" cy="53" rx="38" ry="33" fill="' + yellow + '" stroke="#a8751c" stroke-width="2"/>' +
      '<ellipse cx="63" cy="46" rx="33" ry="22" fill="url(#vp-pikachu-glow)"/>' +
      '<ellipse cx="31" cy="68" rx="8.3" ry="7.6" fill="#f25a55" opacity=".94"/>' +
      '<ellipse cx="95" cy="68" rx="8.3" ry="7.6" fill="#f25a55" opacity=".94"/>' +
      eyesSvg(state, { x1: 48, x2: 78, y: 49, rx: 8.8, ry: 11.4, eyeFill: "#30251a", pupil: "#30251a", glint: "#fffdf3", solidEyes: true, brow: "#6d4d19" }) +
      '<path d="M60.5 59 Q63 57.5 65.5 59 Q64 62 62.2 61.5 Z" fill="#2b2522"/>' +
      mouthSvg(state, { x: 63, y: 67, stroke: "#5d3c1b", fill: "#4a2c28", accent: "#ffb2a1" }) +
      extrasSvg(state, { accent: "#ffd84b", ink: "#5c431c", paw: "#ffe27e" });
    return petShell("pikachu", svgDefs("vp-pikachu", ["#ffe56a", "#f5b82e"]), content);
  }

  function gokuSvg(state) {
    const skin = "url(#vp-goku-fur)";
    const hair = "#191923";
    let content = shadowSvg() +
      feetSvg({ fill: "#2c3147", y: 107, rx: 10.8, toe: "#7992bd" }) +
      // Orange gi, blue undershirt and belt.
      '<ellipse cx="63" cy="94" rx="24" ry="19" fill="url(#vp-goku-glow)"/>' +
      '<path d="M41 84 Q63 75 85 84 L89 106 Q63 116 37 106 Z" fill="#f28a2f" stroke="#9a4a20" stroke-width="2"/>' +
      '<path d="M51 82 L63 92 L75 82 L72 79 L63 86 L54 79 Z" fill="#2e65b3"/>' +
      '<path d="M40 101 Q63 108 86 101" fill="none" stroke="#2e5c9e" stroke-width="6" stroke-linecap="round"/>' +
      '<ellipse cx="39" cy="92" rx="7" ry="11" transform="rotate(22 39 92)" fill="#ee8128" stroke="#9a4a20" stroke-width="1.5"/>' +
      '<ellipse cx="87" cy="92" rx="7" ry="11" transform="rotate(-22 87 92)" fill="#ee8128" stroke="#9a4a20" stroke-width="1.5"/>' +
      '<circle cx="34" cy="100" r="6" fill="#2e65b3"/><circle cx="92" cy="100" r="6" fill="#2e65b3"/>' +
      // Spiky black hair silhouette.
      '<path d="M25 57 L9 42 L24 40 L12 21 L35 29 L36 7 L49 25 L63 1 L75 24 L94 5 L92 29 L115 17 L105 40 L117 45 L101 58 Z" fill="' + hair + '" stroke="#080910" stroke-width="2" stroke-linejoin="round"/>' +
      '<path d="M36 30 L46 14 L50 29 M63 12 L63 30 M79 14 L81 32" fill="none" stroke="#454b66" stroke-width="2.5" stroke-linecap="round" opacity=".8"/>' +
      // Face and ears.
      '<circle cx="27" cy="60" r="7" fill="#f2b98d" stroke="#935536" stroke-width="1.5"/>' +
      '<circle cx="99" cy="60" r="7" fill="#f2b98d" stroke="#935536" stroke-width="1.5"/>' +
      '<ellipse cx="63" cy="59" rx="35" ry="31" fill="' + skin + '" stroke="#a36042" stroke-width="2"/>' +
      '<path d="M32 41 Q44 34 52 35 L55 47 Q46 44 37 49 Z" fill="' + hair + '"/>' +
      '<path d="M94 41 Q82 34 74 35 L71 47 Q80 44 89 49 Z" fill="' + hair + '"/>' +
      '<path d="M61 34 Q67 38 74 35" fill="none" stroke="#9a5c3e" stroke-width="2" stroke-linecap="round"/>' +
      eyesSvg(state, { x1: 49, x2: 77, y: 55, rx: 8.7, ry: 11.2, eyeFill: "#fffdf4", pupil: "#201d27", eyeStroke: "#302a35", brow: "#191923" }) +
      '<path d="M63 59 Q60 62 63 63 Q66 62 63 59 Z" fill="#d48b69"/>' +
      mouthSvg(state, { x: 63, y: 70, stroke: "#5a342a", fill: "#4b2b2d", accent: "#e88f86" }) +
      extrasSvg(state, { accent: "#ffd34a", ink: "#4e3b30", paw: "#f3b68a" });
    return petShell("goku", svgDefs("vp-goku", ["#ffcf9e", "#e6a174"]), content);
  }

  function buuSvg(state) {
    const pink = "url(#vp-buu-fur)";
    let content = shadowSvg() +
      // Cape edges behind the body.
      '<path d="M42 86 Q26 95 26 110 L45 112 Z" fill="#5b3a8e" stroke="#332354" stroke-width="1.7"/>' +
      '<path d="M84 86 Q100 95 100 110 L81 112 Z" fill="#5b3a8e" stroke="#332354" stroke-width="1.7"/>' +
      feetSvg({ fill: "#f4d3dd", y: 108, rx: 10.3, toe: "#b87a92" }) +
      // Soft pink body, cream belly, black vest and purple trousers.
      '<ellipse cx="63" cy="94" rx="24" ry="20" fill="' + pink + '" stroke="#9f5577" stroke-width="1.8"/>' +
      '<ellipse cx="63" cy="97" rx="16" ry="14" fill="#f7e3b4" stroke="#d4ad62" stroke-width="1.4"/>' +
      '<path d="M37 86 Q63 94 89 86 L86 94 Q63 103 40 95 Z" fill="#302b3b"/>' +
      '<path d="M39 103 Q63 112 87 103 L86 111 L40 111 Z" fill="#8058b7" stroke="#49336f" stroke-width="1.5"/>' +
      // Head tentacle.
      '<path d="M69 17 Q73 4 84 5 Q78 2 74 8 Q72 14 69 19" fill="none" stroke="#e386a8" stroke-width="5" stroke-linecap="round"/>' +
      // Huge round head.
      '<ellipse cx="63" cy="50" rx="42" ry="37" fill="' + pink + '" stroke="#a75a7e" stroke-width="2"/>' +
      '<ellipse cx="63" cy="40" rx="34" ry="23" fill="url(#vp-buu-glow)"/>' +
      '<path d="M32 71 Q43 82 56 81" fill="none" stroke="#f3a8c0" stroke-width="3.5" stroke-linecap="round" opacity=".7"/>' +
      '<path d="M94 71 Q83 82 70 81" fill="none" stroke="#f3a8c0" stroke-width="3.5" stroke-linecap="round" opacity=".7"/>' +
      // Small eyes, red irises, cheerful face.
      eyesSvg(state, { x1: 48, x2: 78, y: 47, rx: 10.8, ry: 13.5, eyeFill: "#fffdf7", pupil: "#9e394b", eyeStroke: "#5a3642", brow: "#8c4b64" }) +
      '<path d="M60 61 Q63 58.5 66 61 Q63 63 60 61 Z" fill="#b66080"/>' +
      mouthSvg(state, { x: 63, y: 68, stroke: "#6e314b", fill: "#6f2f49", accent: "#ff9dbb" }) +
      '<circle cx="34" cy="65" r="4" fill="#f28fb1" opacity=".65"/><circle cx="92" cy="65" r="4" fill="#f28fb1" opacity=".65"/>' +
      extrasSvg(state, { accent: "#ffd45a", ink: "#5d3856", paw: "#f5b8cd" });
    return petShell("buu", svgDefs("vp-buu", ["#ffbed8", "#eb86b0"]), content);
  }

  const SVG_BUILDERS = {
    cat: catSvg,
    kabuta: kabutaSvg,
    doraemon: doraemonSvg,
    pikachu: pikachuSvg,
    goku: gokuSvg,
    buu: buuSvg,
  };

  function builtinSvg(id, state) {
    const builder = SVG_BUILDERS[id] || SVG_BUILDERS.cat;
    return builder(state);
  }

  /**
   * Build the DOM for a built-in inline SVG pet or a custom uploaded pet.
   * The caller only needs to replace the returned node when its render key changes.
   */
  function buildSprite(settings, petId, state, size) {
    const sprite = document.createElement("div");
    const builtin = SVG_BUILDERS[petId] !== undefined;
    const pet = (settings && settings.pets || []).find(function (entry) {
      return entry.id === petId;
    });
    let animation = DEFAULT_ANIMS[state] || "breathe";
    let speed = 1;
    if (!builtin && pet) {
      animation = animFor(pet, state);
      speed = Math.max(0.25, Math.min(3, Number(pet.speed) || 1));
    }
    sprite.className = "pet-sprite builtin-" + (builtin ? petId : "custom") +
      " state-" + state + " anim-" + animation;
    sprite.dataset.state = state;
    sprite.dataset.petId = petId;
    sprite.style.width = size + "px";
    sprite.style.height = size + "px";
    sprite.style.setProperty("--pet-speed", String(speed));
    const animationSeconds = {
      sleepy: 3.2, breathe: 2.8, wobble: 2.2, bounce: 1.25, jump: 1.75, pulse: 1.7,
      shake: 0.55, float: 2.6, sway: 2.35, nod: 1.9, spin: 3.4,
    };
    sprite.style.setProperty(
      "--pet-duration",
      ((animationSeconds[animation] || 2.8) / speed).toFixed(3) + "s"
    );
    sprite.setAttribute("role", "img");
    sprite.setAttribute("aria-label", petName(settings, petId) + "，" + (STATE_LABELS[state] || state));

    if (builtin) {
      sprite.innerHTML = builtinSvg(petId, state);
    } else {
      const img = document.createElement("img");
      img.alt = pet ? pet.name : "自定义宠物";
      img.draggable = false;
      img.decoding = "async";
      img.className = "custom-pet-image";
      sprite.appendChild(img);
      loadPetImage(petId).then(function (source) {
        img.src = source;
      }).catch(function () {
        sprite.classList.add("image-load-failed");
        sprite.setAttribute("aria-label", "宠物图片加载失败");
      });
    }
    return sprite;
  }

  function formatElapsed(ms) {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    if (seconds < 60) return seconds + " 秒";
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return minutes + " 分 " + (seconds % 60) + " 秒";
    return Math.floor(minutes / 60) + " 小时 " + (minutes % 60) + " 分";
  }

  function agoText(timestamp, now) {
    const minutes = Math.max(0, Math.floor((now - timestamp) / 60000));
    return minutes < 1 ? "刚刚" : minutes + " 分钟前";
  }

  window.VP = {
    invoke: invoke,
    listen: listen,
    currentWindow: currentWindow,
    STATE_KEYS: STATE_KEYS,
    STATE_LABELS: STATE_LABELS,
    STATE_ICONS: STATE_ICONS,
    SOURCE_LABELS: SOURCE_LABELS,
    BUILTINS: BUILTINS,
    ANIMS: ANIMS,
    DEFAULT_ANIMS: DEFAULT_ANIMS,
    builtinName: builtinName,
    petName: petName,
    animFor: animFor,
    loadPetImage: loadPetImage,
    eyesSvg: eyesSvg,
    mouthSvg: mouthSvg,
    feetSvg: feetSvg,
    extrasSvg: extrasSvg,
    starSvg: starSvg,
    builtinSvg: builtinSvg,
    buildSprite: buildSprite,
    formatElapsed: formatElapsed,
    agoText: agoText,
  };
})();
