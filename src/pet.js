(function () {
  "use strict";

  var settings = null;
  var snapshot = { state: "sleeping", sessions: [] };
  var spriteKey = "";
  var islandSpriteKey = "";
  var ISLAND_PET_SIZE = 36;
  var panelHovered = false;
  var panelHideTimer = null;
  var lastRequestedSize = "";
  var fitQueued = false;
  var drag = null;
  var openingSettings = false;
  var previousSimpleMode = false;

  var el = {};

  function $(id) {
    return document.getElementById(id);
  }

  function make(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function isSimpleMode() {
    return Boolean(settings && settings.simple_mode);
  }

  function activeSessions() {
    return (snapshot.sessions || []).filter(function (session) {
      return ["thinking", "working", "waiting", "error"].indexOf(session.effective) !== -1;
    });
  }

  function stateSession(state) {
    var sessions = snapshot.sessions || [];
    return sessions.find(function (entry) {
      return entry.effective === state;
    }) || sessions[0] || null;
  }

  function islandSessions() {
    return (snapshot.sessions || []).filter(function (session) {
      return ["thinking", "working", "waiting", "error", "done"].indexOf(session.effective) !== -1;
    });
  }

  function islandCollapsedWidth(state) {
    if (state === "sleeping" || state === "idle") return 176;
    if (state === "done" || state === "error") return 288;
    return 332;
  }

  function renderSprite(force) {
    if (!settings) return;
    var state = snapshot.state || "sleeping";
    var petId = settings.active_pet || "cat";
    var pet = (settings.pets || []).find(function (entry) {
      return entry.id === petId;
    });
    var key = [petId, state, settings.pet_size, pet ? JSON.stringify(pet) : "builtin"].join("|");
    if (!force && key === spriteKey) return;
    spriteKey = key;
    var sprite = VP.buildSprite(settings, petId, state, Number(settings.pet_size) || 120);
    el.spriteMount.replaceChildren(sprite);
    el.spriteMount.style.opacity = String(
      Math.max(0.3, Math.min(1, Number(settings.opacity) || 1))
    );
    el.spriteMount.style.transition = "opacity 160ms ease";
  }

  function bubbleTextFor(session) {
    var head = String(session.detail || "").trim() || String(session.project || "").trim() ||
      String(session.title || "").trim() || "正在处理";
    var text = head;
    if (Array.isArray(session.progress) && session.progress.length === 2) {
      text += " " + session.progress[0] + "/" + session.progress[1];
    }
    if (session.project) text += " · " + session.project;
    return text;
  }

  function renderBubble() {
    var state = snapshot.state || "sleeping";
    if (state === "sleeping" || state === "idle" || !snapshot.sessions || !snapshot.sessions.length) {
      el.bubble.hidden = true;
      el.bubble.removeAttribute("data-state");
      return;
    }
    var session = stateSession(state);
    if (!session) {
      el.bubble.hidden = true;
      return;
    }
    el.bubble.hidden = false;
    el.bubble.dataset.state = state;
    el.bubbleBadge.dataset.state = state;
    el.bubbleBadge.textContent = VP.STATE_LABELS[state] || state;
    el.bubbleText.textContent = bubbleTextFor(session);
  }

  function elapsedText(session, now) {
    if (Number.isFinite(session.turn_started_at)) {
      return VP.formatElapsed(now - session.turn_started_at);
    }
    return VP.agoText(session.updated_at || now, now);
  }

  function makeElapsed(session) {
    var node = make("span", "elapsed");
    node.dataset.updated = String(session.updated_at || "");
    if (Number.isFinite(session.turn_started_at)) {
      node.dataset.start = String(session.turn_started_at);
    } else {
      node.dataset.start = "";
    }
    node.textContent = elapsedText(session, Date.now());
    return node;
  }

  function makeProgress(progress) {
    var row = make("div", "session-progress");
    var track = make("div", "progress-track");
    var fill = make("div", "progress-fill");
    var total = Math.max(1, Number(progress[1]) || 1);
    var percentage = Math.max(0, Math.min(100, (Number(progress[0]) || 0) / total * 100));
    fill.style.width = percentage + "%";
    track.appendChild(fill);
    row.appendChild(track);
    row.appendChild(make("span", "progress-text", progress[0] + "/" + progress[1]));
    return row;
  }

  function makeSessionCard(session) {
    var card = make("article", "session-card");
    card.dataset.state = session.effective || session.state || "working";

    var main = make("div", "session-main");
    var detail = make("div", "session-detail" + (session.detail ? "" : " is-empty"));
    detail.textContent = session.detail || (VP.STATE_LABELS[session.effective] || "处理中");
    if (session.detail) detail.title = session.detail;
    main.appendChild(detail);

    var metaParts = [];
    if (session.project) metaParts.push(session.project);
    if (session.title) metaParts.push(session.title);
    var meta = make("div", "session-title", metaParts.join(" · ") || "未命名会话");
    meta.title = metaParts.join(" · ");
    main.appendChild(meta);
    main.appendChild(make("div", "session-source", VP.SOURCE_LABELS[session.agent] || session.agent || ""));
    card.appendChild(main);

    var side = make("div", "session-side");
    var badge = make("span", "status-badge", VP.STATE_LABELS[session.effective] || session.effective);
    badge.dataset.state = session.effective || "working";
    side.appendChild(badge);
    side.appendChild(makeElapsed(session));
    card.appendChild(side);

    if (Array.isArray(session.progress) && session.progress.length === 2 && session.progress[1] > 0) {
      card.appendChild(makeProgress(session.progress));
    }
    return card;
  }

  function makeIslandSession(session) {
    var state = session.effective || session.state || "working";
    var label = VP.STATE_LABELS[state] || state;
    var card = make("article", "island-session");
    card.dataset.state = state;

    var top = make("div", "island-session-top");
    top.appendChild(make("span", "island-session-state", label));
    top.appendChild(makeElapsed(session));
    card.appendChild(top);

    var detail = make("div", "island-session-detail", session.detail || label);
    if (session.detail) detail.title = session.detail;
    card.appendChild(detail);

    var metaParts = [];
    if (session.project) metaParts.push(session.project);
    if (session.title) metaParts.push(session.title);
    var meta = make("div", "island-session-meta", metaParts.join(" · ") || "未命名会话");
    meta.title = metaParts.join(" · ");
    card.appendChild(meta);

    if (Array.isArray(session.progress) && session.progress.length === 2 && session.progress[1] > 0) {
      var progress = makeProgress(session.progress);
      progress.classList.add("island-session-progress");
      card.appendChild(progress);
    }
    return card;
  }

  function renderPanel() {
    var sessions = activeSessions();
    el.panelSessions.replaceChildren();
    sessions.forEach(function (session) {
      el.panelSessions.appendChild(makeSessionCard(session));
    });
    el.panelCount.textContent = String(sessions.length);
  }

  function renderIsland() {
    var state = snapshot.state || "sleeping";
    el.island.dataset.state = state;
    el.islandLabel.textContent = VP.STATE_LABELS[state] || state;

    var petId = settings.active_pet || "cat";
    var pet = (settings.pets || []).find(function (entry) {
      return entry.id === petId;
    });
    var petKey = [petId, state, pet ? JSON.stringify(pet) : "builtin"].join("|");
    if (petKey !== islandSpriteKey) {
      islandSpriteKey = petKey;
      el.islandPet.replaceChildren(
        VP.buildSprite(settings, petId, state, ISLAND_PET_SIZE)
      );
    }

    var top = stateSession(state);
    var inactive = state === "sleeping" || state === "idle";
    var summary;
    if (!inactive && top) {
      summary = String(top.detail || "").trim() || String(top.project || "").trim() ||
        String(top.title || "").trim() || "正在处理";
      if (Array.isArray(top.progress) && top.progress.length === 2) {
        summary += " " + top.progress[0] + "/" + top.progress[1];
      }
    } else if (state === "idle") {
      summary = "随时待命";
    } else {
      summary = "正在休息";
    }
    el.islandSummary.textContent = summary;
    el.islandSummary.title = summary;

    el.islandTime.replaceChildren();
    if (!inactive && top) {
      var time = makeElapsed(top);
      time.classList.add("island-time-value");
      el.islandTime.appendChild(time);
    }

    var sessions = islandSessions();
    el.islandSessions.replaceChildren();
    sessions.slice(0, 4).forEach(function (session) {
      el.islandSessions.appendChild(makeIslandSession(session));
    });
    el.islandEmpty.hidden = sessions.length > 0;
    el.islandEmpty.textContent = state === "done" ? "任务完成了，休息一下。" : "现在没有进行中的会话";
  }

  function updateHoverState() {
    if (!settings) return;
    if (isSimpleMode()) {
      el.panel.hidden = true;
      el.bubble.hidden = true;
      el.islandExpanded.hidden = !panelHovered;
      el.island.classList.toggle("is-open", panelHovered);
    } else {
      el.islandExpanded.hidden = true;
      el.island.classList.remove("is-open");
      el.panel.hidden = !(panelHovered && activeSessions().length > 0);
    }
  }

  function updateElapsed() {
    if (!settings) return;
    var now = Date.now();
    document.querySelectorAll(".elapsed").forEach(function (node) {
      var start = node.dataset.start;
      if (start) {
        node.textContent = VP.formatElapsed(now - Number(start));
      } else {
        var updated = Number(node.dataset.updated);
        if (updated) node.textContent = VP.agoText(updated, now);
      }
    });
  }

  function fitWindow(force) {
    if (!settings) return;
    var width;
    var height;
    var requested;
    if (isSimpleMode()) {
      var state = snapshot.state || "sleeping";
      width = panelHovered ? 360 : islandCollapsedWidth(state);
      // Lay out at the target width before measuring, while the native window
      // is still its previous width. The top-center resize keeps this smooth.
      el.content.style.width = width + "px";
      height = Math.max(44, Math.min(620, el.content.offsetHeight));
      requested = "island:" + width + "x" + height;
    } else {
      el.content.style.width = "";
      var size = Number(settings.pet_size) || 120;
      var extraAbove = el.bubble.hidden ? 0 : el.bubble.offsetHeight + 5;
      // Keep the full content inside the backend's 900px maximum height.
      el.panel.style.maxHeight = Math.max(96, 888 - size - 24 - extraAbove) + "px";
      var contentHeight = el.content.offsetHeight;
      height = Math.max(100, Math.min(900, Math.max(size + 24, contentHeight + 14)));
      width = Math.max(360, Math.min(600, size + 60));
      requested = "pet:" + width + "x" + height;
    }
    if (!force && requested === lastRequestedSize) return;
    lastRequestedSize = requested;
    VP.invoke("resize_pet", { width: width, height: height }).catch(function (error) {
      lastRequestedSize = "";
      console.error("Vibe Pet: resize failed", error);
    });
  }

  function scheduleFit(force) {
    if (fitQueued && !force) return;
    fitQueued = true;
    requestAnimationFrame(function () {
      fitQueued = false;
      fitWindow(Boolean(force));
    });
  }

  function renderAll(forceSprite) {
    if (!settings) return;
    var simple = isSimpleMode();
    if (simple !== previousSimpleMode) {
      previousSimpleMode = simple;
      panelHovered = false;
      if (panelHideTimer) {
        clearTimeout(panelHideTimer);
        panelHideTimer = null;
      }
    }
    document.body.classList.toggle("mode-island", simple);

    if (simple) {
      el.island.hidden = false;
      el.bubble.hidden = true;
      el.panel.hidden = true;
      el.stage.hidden = true;
      el.island.style.opacity = String(
        Math.max(0.3, Math.min(1, Number(settings.opacity) || 1))
      );
      renderIsland();
      updateHoverState();
    } else {
      el.island.hidden = true;
      el.islandExpanded.hidden = true;
      el.island.classList.remove("is-open");
      el.island.style.opacity = "";
      el.stage.hidden = false;
      renderSprite(Boolean(forceSprite));
      renderBubble();
      renderPanel();
      updateHoverState();
    }
    scheduleFit();
  }

  function openSettings() {
    if (openingSettings) return;
    openingSettings = true;
    VP.invoke("open_settings").catch(function (error) {
      console.error("Vibe Pet: open_settings failed", error);
    }).finally(function () {
      openingSettings = false;
    });
  }

  function endDrag() {
    if (!drag) return;
    drag = null;
    el.stage.classList.remove("is-dragging");
    el.island.classList.remove("is-dragging");
  }

  function bindSurface(surface) {
    surface.addEventListener("mousedown", function (event) {
      if (event.button !== 0) return;
      drag = { startX: event.screenX, startY: event.screenY, active: false };
    });
    surface.addEventListener("dblclick", function (event) {
      event.preventDefault();
      openSettings();
    });
    surface.addEventListener("contextmenu", function (event) {
      event.preventDefault();
      openSettings();
    });
  }

  function bindEvents() {
    document.body.addEventListener("mouseenter", function () {
      if (panelHideTimer) {
        clearTimeout(panelHideTimer);
        panelHideTimer = null;
      }
      panelHovered = true;
      updateHoverState();
      scheduleFit();
    });
    document.body.addEventListener("mouseleave", function () {
      if (panelHideTimer) clearTimeout(panelHideTimer);
      panelHideTimer = setTimeout(function () {
        panelHideTimer = null;
        panelHovered = false;
        updateHoverState();
        scheduleFit();
      }, 250);
    });

    bindSurface(el.stage);
    bindSurface(el.island);
    window.addEventListener("mousemove", function (event) {
      if (!drag) return;
      if ((event.buttons & 1) === 0) {
        endDrag();
        return;
      }
      if (drag.active) return;
      var dx = event.screenX - drag.startX;
      var dy = event.screenY - drag.startY;
      if (Math.hypot(dx, dy) > 3) {
        drag.active = true;
        el.stage.classList.add("is-dragging");
        el.island.classList.add("is-dragging");
        var win = VP.currentWindow();
        if (win && win.startDragging) {
          win.startDragging().catch(function (error) {
            console.error("Vibe Pet: startDragging failed", error);
          }).finally(endDrag);
        } else {
          endDrag();
        }
      }
    });
    window.addEventListener("mouseup", endDrag);
    window.addEventListener("blur", endDrag);
    window.addEventListener("resize", function () {
      scheduleFit();
    });
  }

  async function init() {
    el = {
      content: $("content"),
      panel: $("panel"),
      panelSessions: $("panel-sessions"),
      panelCount: $("panel-count"),
      bubble: $("bubble"),
      bubbleBadge: $("bubble-badge"),
      bubbleText: $("bubble-text"),
      stage: $("stage"),
      spriteMount: $("sprite-mount"),
      island: $("island"),
      islandPet: $("island-pet"),
      islandLabel: $("island-label"),
      islandSummary: $("island-summary"),
      islandTime: $("island-time"),
      islandExpanded: $("island-expanded"),
      islandSessions: $("island-sessions"),
      islandEmpty: $("island-empty"),
    };
    bindEvents();
    try {
      var state = await VP.invoke("get_state");
      settings = state.settings;
      snapshot = state.snapshot || snapshot;
      window.__VIBE_PET_HOOK_PORT__ = state.hook_port;
      window.__VIBE_PET_VERSION__ = state.version;
      renderAll(true);
      scheduleFit(true);
    } catch (error) {
      console.error("Vibe Pet: get_state failed", error);
      return;
    }
    await VP.listen("snapshot", function (event) {
      snapshot = event.payload || snapshot;
      renderAll(false);
    });
    await VP.listen("settings", function (event) {
      settings = event.payload || settings;
      renderAll(true);
    });
    setInterval(updateElapsed, 1000);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
