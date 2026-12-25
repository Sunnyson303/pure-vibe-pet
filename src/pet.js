(function () {
  "use strict";

  var settings = null;
  var snapshot = { state: "sleeping", sessions: [] };
  var spriteKey = "";
  var panelHovered = false;
  var panelHideTimer = null;
  var lastRequestedSize = "";
  var fitQueued = false;
  var drag = null;
  var openingSettings = false;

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

  function activeSessions() {
    return (snapshot.sessions || []).filter(function (session) {
      return ["thinking", "working", "waiting", "error"].indexOf(session.effective) !== -1;
    });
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
    var session = snapshot.sessions.find(function (entry) {
      return entry.effective === state;
    }) || snapshot.sessions[0];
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

  function renderPanel() {
    var sessions = activeSessions();
    el.panelSessions.replaceChildren();
    sessions.forEach(function (session) {
      el.panelSessions.appendChild(makeSessionCard(session));
    });
    el.panelCount.textContent = String(sessions.length);
  }

  function updatePanelVisibility() {
    var show = panelHovered && activeSessions().length > 0;
    el.panel.hidden = !show;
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
    var size = Number(settings.pet_size) || 120;
    var extraAbove = el.bubble.hidden ? 0 : el.bubble.offsetHeight + 5;
    // Keep the full content inside the backend's 900px maximum height.
    el.panel.style.maxHeight = Math.max(96, 888 - size - 24 - extraAbove) + "px";
    var contentHeight = el.content.offsetHeight;
    var height = Math.max(100, Math.min(900, Math.max(size + 24, contentHeight + 14)));
    var width = Math.max(360, Math.min(600, size + 60));
    var requested = width + "x" + height;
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
    renderSprite(Boolean(forceSprite));
    renderBubble();
    renderPanel();
    updatePanelVisibility();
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
  }

  function bindEvents() {
    document.body.addEventListener("mouseenter", function () {
      if (panelHideTimer) {
        clearTimeout(panelHideTimer);
        panelHideTimer = null;
      }
      panelHovered = true;
      updatePanelVisibility();
      scheduleFit();
    });
    document.body.addEventListener("mouseleave", function () {
      if (panelHideTimer) clearTimeout(panelHideTimer);
      panelHideTimer = setTimeout(function () {
        panelHideTimer = null;
        panelHovered = false;
        updatePanelVisibility();
        scheduleFit();
      }, 250);
    });

    el.stage.addEventListener("mousedown", function (event) {
      if (event.button !== 0) return;
      drag = { startX: event.screenX, startY: event.screenY, active: false };
    });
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
    el.stage.addEventListener("dblclick", function (event) {
      event.preventDefault();
      openSettings();
    });
    el.stage.addEventListener("contextmenu", function (event) {
      event.preventDefault();
      openSettings();
    });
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
