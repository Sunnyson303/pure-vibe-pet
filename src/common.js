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

  function blushSvg(opts) {
    const o = opts || {};
    const x1 = o.x1 === undefined ? 31 : o.x1;
    const x2 = o.x2 === undefined ? 95 : o.x2;
    const y = o.y === undefined ? 67 : o.y;
    const rx = o.rx === undefined ? 7 : o.rx;
    const ry = o.ry === undefined ? 4 : o.ry;
    const color = o.color || "#ff93a8";
    const opacity = o.opacity === undefined ? ".38" : String(o.opacity);
    return '<g class="blush" fill="' + color + '" opacity="' + opacity + '">' +
      '<ellipse cx="' + x1 + '" cy="' + y + '" rx="' + rx + '" ry="' + ry + '"/>' +
      '<ellipse cx="' + x2 + '" cy="' + y + '" rx="' + rx + '" ry="' + ry + '"/></g>';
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
        markup += '<ellipse cx="' + (cx + dx - erx * 0.3) + '" cy="' + (y + dy - ery * 0.36) + '" rx="' + (erx * 0.3) + '" ry="' + (ery * 0.26) + '" fill="' + glint + '"/>';
        markup += '<circle cx="' + (cx + dx + erx * 0.3) + '" cy="' + (y + dy + ery * 0.28) + '" r="' + Math.max(1.15, erx * 0.14) + '" fill="' + glint + '" opacity=".9"/>';
        if (wide) {
          markup += '<circle cx="' + (cx + dx - erx * 0.02) + '" cy="' + (y + dy + ery * 0.34) + '" r="' + Math.max(1.1, erx * 0.13) + '" fill="' + glint + '" opacity=".85"/>';
        }
      } else {
        markup += '<ellipse cx="' + cx + '" cy="' + y + '" rx="' + erx + '" ry="' + ery + '" fill="' + eyeFill + '" stroke="' + stroke + '" stroke-width="1.8"/>';
        markup += '<ellipse cx="' + (cx + dx) + '" cy="' + (y + dy) + '" rx="' + (erx * 0.57) + '" ry="' + (ery * 0.69) + '" fill="' + pupil + '"/>';
        markup += '<circle cx="' + (cx + dx - erx * 0.2) + '" cy="' + (y + dy - ery * 0.3) + '" r="' + Math.max(1.6, erx * 0.26) + '" fill="' + glint + '"/>';
        markup += '<circle cx="' + (cx + dx + erx * 0.2) + '" cy="' + (y + dy + ery * 0.25) + '" r="' + Math.max(1.15, erx * 0.13) + '" fill="' + glint + '" opacity=".9"/>';
        if (wide) {
          markup += '<circle cx="' + (cx + dx - erx * 0.02) + '" cy="' + (y + dy + ery * 0.36) + '" r="' + Math.max(1.1, erx * 0.13) + '" fill="' + glint + '" opacity=".85"/>';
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
    const dark = "#23293b";
    let content = shadowSvg({ rx: 33, ry: 6 }) +
      // A plush curled tail behind the little body.
      '<path d="M84 94 C103 97 115 84 111 72 C108 65 100 66 100 73 C101 78 105 80 109 76" fill="none" stroke="' + dark + '" stroke-width="8" stroke-linecap="round"/>' +
      feetSvg({ fill: dark, y: 106.5, rx: 10.5, ry: 5.8, toe: "rgba(255,255,255,.3)" }) +
      // Squishy body, cream tummy and stubby paws.
      '<ellipse cx="63" cy="94" rx="23.5" ry="18.5" fill="' + fur + '"/>' +
      '<ellipse cx="63" cy="97" rx="13" ry="11.5" fill="#fff9ef"/>' +
      '<ellipse cx="39" cy="94" rx="6.8" ry="10.2" transform="rotate(20 39 94)" fill="' + fur + '"/>' +
      '<ellipse cx="87" cy="94" rx="6.8" ry="10.2" transform="rotate(-20 87 94)" fill="' + fur + '"/>' +
      '<ellipse cx="37" cy="99" rx="2.4" ry="2.9" fill="#5b6582" opacity=".42"/>' +
      '<ellipse cx="89" cy="99" rx="2.4" ry="2.9" fill="#5b6582" opacity=".42"/>' +
      // Rounded ears with rosy insides.
      '<path d="M26 46 Q20 31 22 14 Q22 9 27 11 L53 30 Z" fill="' + dark + '"/>' +
      '<path d="M100 46 Q106 31 104 14 Q104 9 99 11 L73 30 Z" fill="' + dark + '"/>' +
      '<path d="M30 36 Q27 26 29 18 Q31 16 34 19 L43 31 Q35 32 32 37 Z" fill="#f3a8bb"/>' +
      '<path d="M96 36 Q99 26 97 18 Q95 16 92 19 L83 31 Q91 32 94 37 Z" fill="#f3a8bb"/>' +
      // Extra-large round head for maximum chibi softness.
      '<ellipse cx="63" cy="50" rx="43" ry="36.5" fill="' + fur + '"/>' +
      '<ellipse cx="54" cy="38" rx="33" ry="24" fill="url(#vp-cat-glow)"/>' +
      '<ellipse cx="46" cy="64" rx="18" ry="15" fill="#fffaf0"/>' +
      '<ellipse cx="80" cy="64" rx="18" ry="15" fill="#fffaf0"/>' +
      '<path d="M27 46 Q31 30 41 24" fill="none" stroke="#8794b4" stroke-width="3.2" stroke-linecap="round" opacity=".35"/>' +
      // Whiskers and soft blush.
      '<g stroke="#fff8e9" stroke-width="1.9" stroke-linecap="round" opacity=".96">' +
      '<path d="M34 59 L14 55 M32 66 L12 66 M35 72 L16 78 M92 59 L112 55 M94 66 L114 66 M91 72 L110 78"/></g>' +
      blushSvg({ x1: 32, x2: 94, y: 67, rx: 6, ry: 3.4, color: "#ff8fa7", opacity: ".5" }) +
      // Tiny police cap, tilted just enough to be charming.
      '<g class="police-cap" transform="rotate(-3 63 27)">' +
      '<path d="M27 31 Q29 6 63 7 Q97 6 99 31 Z" fill="#1b2337" stroke="#0d1320" stroke-width="2"/>' +
      '<path d="M35 25 Q39 12 63 12 Q87 12 91 25 Z" fill="#31405f" opacity=".9"/>' +
      '<path d="M27 29 Q63 40 99 29 L96 35 Q63 45 30 35 Z" fill="#0b1220"/>' +
      '<path d="M37 30 Q63 37 89 30" fill="none" stroke="#e6b34a" stroke-width="2.8" stroke-linecap="round"/>' +
      '<circle cx="63" cy="20" r="7.5" fill="#f6ce67" stroke="#906524" stroke-width="1.5"/>' +
      starSvg(63, 20, 4.9, "#fff3b8", 0).replace('class="spark"', 'class="badge-star"').replace(/ style="[^"]*"/, "") +
      '<path d="M34 17 Q41 10 52 9" fill="none" stroke="#5e7097" stroke-width="2.4" stroke-linecap="round" opacity=".55"/>' +
      '</g>' +
      eyesSvg(state, { x1: 44.5, x2: 81.5, y: 51, rx: 11.7, ry: 14.2, eyeFill: "#ffe777", pupil: "#181722", eyeStroke: "#242635", brow: "#f9ecbb" }) +
      '<path d="M59.5 61 Q63 59.2 66.5 61 Q66 65.8 63 65.8 Q60 65.8 59.5 61 Z" fill="#f08da2"/>' +
      '<ellipse cx="61.3" cy="60.8" rx="1.5" ry="1" fill="#fff" opacity=".55"/>' +
      mouthSvg(state, { x: 63, y: 69, stroke: "#3c2a2e", fill: "#3b2632", accent: "#f49bae" }) +
      extrasSvg(state, { accent: "#ffd868", ink: "#4a3854", paw: "#f5ead8" });
    return petShell("cat", svgDefs("vp-cat", ["#424b62", "#1d2132"]), content);
  }

  function kabutaSvg(state) {
    const red = "url(#vp-kabuta-fur)";
    let content = shadowSvg({ rx: 32, ry: 6 }) +
      feetSvg({ fill: "#263c60", y: 107, rx: 10.8, ry: 5.8, toe: "rgba(191,214,245,.55)" }) +
      // Pocket-sized blue suit with rosy little arms.
      '<ellipse cx="63" cy="96" rx="22" ry="18" fill="#2a7ab5" stroke="#16466a" stroke-width="2"/>' +
      '<ellipse cx="58" cy="89" rx="13" ry="8" fill="#62b8e8" opacity=".3"/>' +
      '<ellipse cx="38" cy="94" rx="6.8" ry="10" transform="rotate(22 38 94)" fill="#e44f49" stroke="#8e2c30" stroke-width="1.4"/>' +
      '<ellipse cx="88" cy="94" rx="6.8" ry="10" transform="rotate(-22 88 94)" fill="#e44f49" stroke="#8e2c30" stroke-width="1.4"/>' +
      '<circle cx="63" cy="96" r="9.2" fill="#ffd461" stroke="#8d5918" stroke-width="1.8"/>' +
      '<circle cx="63" cy="96" r="7" fill="none" stroke="#fff0b0" stroke-width="1.3" opacity=".8"/>' +
      starSvg(63, 96, 5.2, "#e95348", 0).replace('class="spark"', 'class="chest-star"').replace(/ style="[^"]*"/, "") +
      // Gold beetle antennae with soft rounded silhouette.
      '<path d="M34 40 Q17 31 13 18 Q11 12 18 13 Q35 16 41 33 Z" fill="#ffd45a" stroke="#9e641e" stroke-width="1.6" stroke-linejoin="round"/>' +
      '<path d="M92 40 Q109 31 113 18 Q115 12 108 13 Q91 16 85 33 Z" fill="#ffd45a" stroke="#9e641e" stroke-width="1.6" stroke-linejoin="round"/>' +
      '<circle cx="19" cy="20" r="3.4" fill="#fff2a8"/><circle cx="107" cy="20" r="3.4" fill="#fff2a8"/>' +
      '<path d="M63 4 Q69.5 18 69.5 28 Q69.5 36 65 42 L61 42 Q56.5 36 56.5 28 Q56.5 18 63 4 Z" fill="#ffd45a" stroke="#9e641e" stroke-width="1.7"/>' +
      '<path d="M63 12 Q67 20 66 30" fill="none" stroke="#fff4b9" stroke-width="2.4" stroke-linecap="round" opacity=".7"/>' +
      // Giant helmet-head makes him read as a tiny plush robot.
      '<ellipse cx="63" cy="51" rx="42.5" ry="37" fill="' + red + '" stroke="#822d2d" stroke-width="2.2"/>' +
      '<ellipse cx="54" cy="38" rx="32" ry="24" fill="url(#vp-kabuta-glow)"/>' +
      '<path d="M28 45 Q33 24 50 18" fill="none" stroke="#ffc0ac" stroke-width="4.2" stroke-linecap="round" opacity=".62"/>' +
      '<ellipse cx="63" cy="60" rx="32" ry="25" fill="#fff2d5" stroke="#a24a42" stroke-width="1.9"/>' +
      '<path d="M35 39 Q51 31 63 34 Q75 31 91 39" fill="none" stroke="#9b2d34" stroke-width="2.2" stroke-linecap="round" opacity=".75"/>' +
      eyesSvg(state, { x1: 47, x2: 79, y: 52, rx: 12.3, ry: 14, eyeFill: "#96f5ed", pupil: "#0e3d5d", eyeStroke: "#17496d", brow: "#7b2632" }) +
      '<path d="M63 55 L60.2 62.5 Q63 65 65.8 62.5 Z" fill="#f1a541" stroke="#9d5c25" stroke-width="1.1"/>' +
      '<ellipse cx="61.3" cy="57.5" rx="1.3" ry=".9" fill="#fff" opacity=".55"/>' +
      blushSvg({ x1: 30, x2: 96, y: 67, rx: 5.6, ry: 3.3, color: "#ef9087", opacity: ".7" }) +
      mouthSvg(state, { x: 63, y: 71, stroke: "#4c2b32", fill: "#442634", accent: "#f57a72" }) +
      extrasSvg(state, { accent: "#ffd45a", ink: "#42304a", paw: "#e9e2d2" });
    return petShell("kabuta", svgDefs("vp-kabuta", ["#ff7061", "#c93441"]), content);
  }

  function doraemonSvg(state) {
    const blue = "url(#vp-doraemon-fur)";
    let content = shadowSvg({ rx: 32, ry: 6 }) +
      feetSvg({ fill: "#fffdf1", y: 107, rx: 12, ry: 6.1, toe: "rgba(54,83,122,.27)" }) +
      // Round little body with a big cream tummy and dimple pocket.
      '<ellipse cx="63" cy="96" rx="22.5" ry="18.5" fill="' + blue + '" stroke="#1b77b6" stroke-width="1.6"/>' +
      '<ellipse cx="63" cy="97" rx="16" ry="15" fill="#fffdf4"/>' +
      '<path d="M50 101 Q63 94 76 101 L76 109 Q63 115 50 109 Z" fill="#d8efff" stroke="#7faed0" stroke-width="1.6"/>' +
      '<path d="M53 102 Q63 109 73 102" fill="none" stroke="#7faed0" stroke-width="1.8" stroke-linecap="round"/>' +
      '<ellipse cx="39" cy="94" rx="6.7" ry="9.8" transform="rotate(22 39 94)" fill="' + blue + '" stroke="#1b77b6" stroke-width="1.3"/>' +
      '<ellipse cx="87" cy="94" rx="6.7" ry="9.8" transform="rotate(-22 87 94)" fill="' + blue + '" stroke="#1b77b6" stroke-width="1.3"/>' +
      '<circle cx="37" cy="102" r="6.4" fill="#fffdf4" stroke="#8aafd0" stroke-width="1.4"/>' +
      '<circle cx="89" cy="102" r="6.4" fill="#fffdf4" stroke="#8aafd0" stroke-width="1.4"/>' +
      // Big glossy blue head, oversized white face.
      '<circle cx="63" cy="49.5" r="42" fill="' + blue + '" stroke="#1b77b6" stroke-width="2.2"/>' +
      '<ellipse cx="54" cy="34" rx="32" ry="23" fill="url(#vp-doraemon-glow)"/>' +
      '<ellipse cx="63" cy="60" rx="33" ry="28.8" fill="#fffdf4"/>' +
      '<path d="M28 45 Q35 24 55 16" fill="none" stroke="#b6ebff" stroke-width="4.3" stroke-linecap="round" opacity=".6"/>' +
      // Sparkly eyes, shiny cherry nose and a wide gentle smile.
      eyesSvg(state, { x1: 50, x2: 76, y: 42.5, rx: 12.1, ry: 15.1, eyeFill: "#ffffff", pupil: "#203049", eyeStroke: "#263b54", brow: "#2b415d" }) +
      '<circle cx="63" cy="58" r="7.6" fill="#ef5352" stroke="#9c2831" stroke-width="1.6"/>' +
      '<ellipse cx="60.2" cy="54.9" rx="2.3" ry="1.55" fill="#ffe2e2" transform="rotate(-25 60.2 54.9)"/>' +
      '<path d="M63 65.5 V73 Q63 82 52.5 81 M63 73 Q63 82 73.5 81" fill="none" stroke="#2d3140" stroke-width="2.9" stroke-linecap="round"/>' +
      '<path d="M49 84 Q63 90 77 84" fill="none" stroke="#eebac2" stroke-width="2.5" stroke-linecap="round" opacity=".75"/>' +
      '<g stroke="#46516b" stroke-width="1.7" stroke-linecap="round"><path d="M42 62 L21 57 M41 68 L20 69 M43 74 L24 81 M84 62 L105 57 M85 68 L106 69 M83 74 L102 81"/></g>' +
      blushSvg({ x1: 34, x2: 92, y: 68, rx: 5.9, ry: 3.5, color: "#ff99b3", opacity: ".48" }) +
      // Red collar and a shiny golden bell.
      '<path d="M36 87 Q63 96 90 87" fill="none" stroke="#e74652" stroke-width="6.2" stroke-linecap="round"/>' +
      '<circle cx="63" cy="92" r="7.6" fill="#ffd863" stroke="#a66b17" stroke-width="1.7"/>' +
      '<ellipse cx="60.5" cy="89.5" rx="2.1" ry="1.5" fill="#fff7d1" opacity=".9"/>' +
      '<path d="M57 92 H69 M63 95 V99" stroke="#926018" stroke-width="1.6" stroke-linecap="round"/>' +
      extrasSvg(state, { accent: "#ffd45a", ink: "#4a405b", paw: "#fffdf4" });
    return petShell("doraemon", svgDefs("vp-doraemon", ["#66c9f6", "#2188ca"]), content);
  }

  function pikachuSvg(state) {
    const yellow = "url(#vp-pikachu-fur)";
    let content = shadowSvg({ rx: 33, ry: 6 }) +
      // Plush lightning-bolt tail.
      '<path d="M86 95 L104 84 L99 78 L120 57 L109 71 L113 76 L91 92 Z" fill="#ffdc55" stroke="#9d701e" stroke-width="2.3" stroke-linejoin="round"/>' +
      '<path d="M86 95 L96 89 L99 95 Z" fill="#a66b27"/>' +
      feetSvg({ fill: "#f0bb38", y: 107, rx: 11.3, ry: 5.9, toe: "#91641e" }) +
      // Soft pear-shaped body with cream tummy.
      '<ellipse cx="63" cy="96" rx="20.5" ry="17" fill="' + yellow + '" stroke="#a8751c" stroke-width="2.1"/>' +
      '<ellipse cx="63" cy="101" rx="11" ry="8.8" fill="#ffeda0" opacity=".8"/>' +
      '<ellipse cx="44" cy="94" rx="5.7" ry="9" transform="rotate(23 44 94)" fill="' + yellow + '" stroke="#a8751c" stroke-width="1.5"/>' +
      '<ellipse cx="82" cy="94" rx="5.7" ry="9" transform="rotate(-23 82 94)" fill="' + yellow + '" stroke="#a8751c" stroke-width="1.5"/>' +
      // Long plush ears with dark tips.
      '<path d="M34 44 Q22 35 16 10 Q14 4 20 6 Q40 14 52 30 Z" fill="' + yellow + '" stroke="#99681f" stroke-width="2.2" stroke-linejoin="round"/>' +
      '<path d="M92 44 Q104 35 110 10 Q112 4 106 6 Q86 14 74 30 Z" fill="' + yellow + '" stroke="#99681f" stroke-width="2.2" stroke-linejoin="round"/>' +
      '<path d="M19 14 Q16 7 20 6 Q30 8 36 13 Q27 14 23 22 Z" fill="#292321"/>' +
      '<path d="M107 14 Q110 7 106 6 Q96 8 90 13 Q99 14 103 22 Z" fill="#292321"/>' +
      // Enormous round head.
      '<ellipse cx="63" cy="52" rx="41" ry="35.5" fill="' + yellow + '" stroke="#a8751c" stroke-width="2.2"/>' +
      '<ellipse cx="54" cy="38" rx="32" ry="23" fill="url(#vp-pikachu-glow)"/>' +
      '<path d="M26 43 Q33 25 52 18" fill="none" stroke="#fff6ad" stroke-width="4.4" stroke-linecap="round" opacity=".62"/>' +
      '<ellipse cx="29" cy="68" rx="9.4" ry="8.6" fill="#ff6d61" opacity=".96"/>' +
      '<ellipse cx="97" cy="68" rx="9.4" ry="8.6" fill="#ff6d61" opacity=".96"/>' +
      '<ellipse cx="26.6" cy="65.4" rx="1.8" ry="1.1" fill="#ffc0b5" opacity=".8"/>' +
      '<ellipse cx="94.6" cy="65.4" rx="1.8" ry="1.1" fill="#ffc0b5" opacity=".8"/>' +
      eyesSvg(state, { x1: 47.8, x2: 78.2, y: 49.5, rx: 10.6, ry: 13.2, eyeFill: "#2f261d", pupil: "#2f261d", glint: "#fffdf3", solidEyes: true, brow: "#6d4d19" }) +
      '<path d="M60.5 59.5 Q63 58.2 65.5 59.5 Q64.2 62.5 63 62.4 Q61.8 62.5 60.5 59.5 Z" fill="#2d2521"/>' +
      mouthSvg(state, { x: 63, y: 68, stroke: "#5d3c1b", fill: "#4a2c28", accent: "#ffb2a1" }) +
      extrasSvg(state, { accent: "#ffd84b", ink: "#5c431c", paw: "#ffe27e" });
    return petShell("pikachu", svgDefs("vp-pikachu", ["#ffec83", "#ffc642"]), content);
  }

  function gokuSvg(state) {
    const skin = "url(#vp-goku-fur)";
    const hair = "#202138";
    let content = shadowSvg({ rx: 32, ry: 6 }) +
      feetSvg({ fill: "#293552", y: 107, rx: 11, ry: 5.9, toe: "#8ba8d4" }) +
      // Teeny orange gi with a soft round tummy.
      '<ellipse cx="63" cy="96" rx="21.5" ry="17.8" fill="url(#vp-goku-glow)"/>' +
      '<path d="M42 84 Q63 77 84 84 L87 106 Q63 115 39 106 Z" fill="#ff9840" stroke="#a45224" stroke-width="2.1"/>' +
      '<path d="M51 82 L63 93 L75 82 L72 79 L63 86 L54 79 Z" fill="#3470c0"/>' +
      '<path d="M40 102 Q63 108 86 102" fill="none" stroke="#3263a8" stroke-width="6" stroke-linecap="round"/>' +
      '<ellipse cx="39" cy="94" rx="6.4" ry="9.6" transform="rotate(22 39 94)" fill="#f58e3b" stroke="#a45224" stroke-width="1.5"/>' +
      '<ellipse cx="87" cy="94" rx="6.4" ry="9.6" transform="rotate(-22 87 94)" fill="#f58e3b" stroke="#a45224" stroke-width="1.5"/>' +
      '<circle cx="35" cy="101" r="5.4" fill="#3470c0"/><circle cx="91" cy="101" r="5.4" fill="#3470c0"/>' +
      '<circle cx="32.5" cy="105" r="4.5" fill="#ffd0a5" stroke="#9f5c3e" stroke-width="1.2"/>' +
      '<circle cx="93.5" cy="105" r="4.5" fill="#ffd0a5" stroke="#9f5c3e" stroke-width="1.2"/>' +
      // Rounded, bouncy Super Saiyan hair with soft spikes.
      '<path d="M27 64 Q12 58 15 46 Q3 38 14 29 Q7 17 24 20 Q24 5 40 15 L39 3 L52 21 Q54 4 63 13 L68 0 L75 18 Q85 8 86 21 Q102 8 99 25 Q115 27 105 43 Q116 52 100 61 Z" fill="' + hair + '" stroke="#0b0c17" stroke-width="2.2" stroke-linejoin="round"/>' +
      '<path d="M34 31 Q42 16 52 17 M64 21 Q70 8 75 19 M83 30 Q93 18 96 27" fill="none" stroke="#58658f" stroke-width="2.4" stroke-linecap="round" opacity=".7"/>' +
      // Pinchable round face with blush and tiny ears.
      '<circle cx="25.5" cy="61" r="6.5" fill="#f5bd92" stroke="#9b5b3d" stroke-width="1.5"/>' +
      '<circle cx="100.5" cy="61" r="6.5" fill="#f5bd92" stroke="#9b5b3d" stroke-width="1.5"/>' +
      '<ellipse cx="63" cy="59" rx="37" ry="32.5" fill="' + skin + '" stroke="#a36042" stroke-width="2.1"/>' +
      '<ellipse cx="54" cy="44" rx="29" ry="20" fill="url(#vp-goku-glow)"/>' +
      // Soft fringe hugging the forehead.
      '<path d="M31 47 Q42 36 54 37 Q50 43 48 50 Q40 45 34 52 Z" fill="' + hair + '"/>' +
      '<path d="M95 47 Q84 36 72 37 Q76 43 78 50 Q86 45 92 52 Z" fill="' + hair + '"/>' +
      '<path d="M60 35 Q65 39 72 36" fill="none" stroke="#99593d" stroke-width="2" stroke-linecap="round"/>' +
      eyesSvg(state, { x1: 48.5, x2: 77.5, y: 56, rx: 9.9, ry: 12.5, eyeFill: "#fffdf4", pupil: "#201d2b", eyeStroke: "#3b2a34", brow: "#1b1c2b" }) +
      blushSvg({ x1: 34, x2: 92, y: 68, rx: 6.3, ry: 3.4, color: "#f18b77", opacity: ".42" }) +
      '<path d="M63 60 Q60 63 63 64 Q66 63 63 60 Z" fill="#d48b69"/>' +
      mouthSvg(state, { x: 63, y: 71, stroke: "#5a342a", fill: "#4b2b2d", accent: "#e88f86" }) +
      extrasSvg(state, { accent: "#ffd34a", ink: "#4e3b30", paw: "#f3b68a" });
    return petShell("goku", svgDefs("vp-goku", ["#ffd9ad", "#f0aa7a"]), content);
  }

  function buuSvg(state) {
    const pink = "url(#vp-buu-fur)";
    let content = shadowSvg({ rx: 33, ry: 6 }) +
      // Marshmallow-soft cape peeking out behind him.
      '<path d="M42 86 Q25 96 25 110 Q25 113 29 113 L45 113 Z" fill="#7450a8" stroke="#3b2b5b" stroke-width="1.8" stroke-linejoin="round"/>' +
      '<path d="M84 86 Q101 96 101 110 Q101 113 97 113 L81 113 Z" fill="#7450a8" stroke="#3b2b5b" stroke-width="1.8" stroke-linejoin="round"/>' +
      feetSvg({ fill: "#ffe2e5", y: 108, rx: 10.8, ry: 5.8, toe: "#c68ca4" }) +
      // Pillowy pink body, golden tummy, tiny vest and purple trousers.
      '<ellipse cx="63" cy="97" rx="22.5" ry="18.5" fill="' + pink + '" stroke="#9f5577" stroke-width="2"/>' +
      '<ellipse cx="63" cy="99" rx="15.2" ry="13.5" fill="#ffedbe" stroke="#d4ad62" stroke-width="1.5"/>' +
      '<ellipse cx="57.5" cy="93" rx="7" ry="4.3" fill="#fff7d9" opacity=".5"/>' +
      '<path d="M38 85 Q63 94 88 85 L85 93 Q63 102 41 93 Z" fill="#393247"/>' +
      '<path d="M39 104 Q63 113 87 104 L86 111 L40 111 Z" fill="#8e66c4" stroke="#4d3774" stroke-width="1.6"/>' +
      // A single curly head tentacle.
      '<path d="M68 17 C72 3 86 1 91 8 C95 14 87 18 84 13" fill="none" stroke="#e485ab" stroke-width="5.5" stroke-linecap="round"/>' +
      '<circle cx="91" cy="8" r="4.7" fill="#f7a6c4"/>' +
      // Enormous marshmallow head.
      '<ellipse cx="63" cy="49" rx="45" ry="39.5" fill="' + pink + '" stroke="#a75a7e" stroke-width="2.2"/>' +
      '<ellipse cx="54" cy="36" rx="36" ry="26" fill="url(#vp-buu-glow)"/>' +
      '<path d="M27 38 Q36 21 56 15" fill="none" stroke="#ffe4ec" stroke-width="4.3" stroke-linecap="round" opacity=".54"/>' +
      '<path d="M30 74 Q41 83 54 82 M96 74 Q85 83 72 82" fill="none" stroke="#ffb9ce" stroke-width="3.3" stroke-linecap="round" opacity=".72"/>' +
      // Big ruby eyes and a sweet rosy face.
      eyesSvg(state, { x1: 47, x2: 79, y: 47, rx: 12.5, ry: 15.2, eyeFill: "#fffdf7", pupil: "#a23a53", eyeStroke: "#5a3642", brow: "#8c4b64" }) +
      '<path d="M60 62 Q63 59.3 66 62 Q63 65.2 60 62 Z" fill="#b66080"/>' +
      mouthSvg(state, { x: 63, y: 69.5, stroke: "#6e314b", fill: "#6f2f49", accent: "#ff9dbb" }) +
      blushSvg({ x1: 30, x2: 96, y: 67, rx: 7.3, ry: 4.5, color: "#f78cb1", opacity: ".58" }) +
      extrasSvg(state, { accent: "#ffd45a", ink: "#5d3856", paw: "#f5b8cd" });
    return petShell("buu", svgDefs("vp-buu", ["#ffc9e0", "#f397bf"]), content);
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
