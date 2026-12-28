(function () {
  "use strict";

  var settings = null;
  var hookPort = 47821;
  var version = "0.1.1";
  var activeTab = "pets";
  var previewState = "idle";
  var sliderDragging = false;
  var uploadBusy = false;
  var dragDepth = 0;
  var toastTimer = null;
  var deleteArmedId = null;
  var deleteTimer = null;
  var pendingTimer = null;
  var revision = 0;
  var savedRevision = 0;
  var saveChain = Promise.resolve();

  var TABS = {
    pets: {
      eyebrow: "COMPANIONS",
      title: "宠物",
      subtitle: "选一个陪你写代码的桌面伙伴。",
    },
    general: {
      eyebrow: "APPEARANCE & BEHAVIOR",
      title: "通用",
      subtitle: "调整大小、不透明度，以及它如何出现在桌面上。",
    },
    sources: {
      eyebrow: "INTEGRATIONS",
      title: "接入",
      subtitle: "连接本机日志与 Hook，让状态实时出现在宠物身上。",
    },
  };

  var STATE_ORDER = ["waiting", "error", "working", "thinking", "done", "idle", "sleeping"];
  var STATE_DESCRIPTIONS = {
    sleeping: "10 分钟没有活动",
    idle: "等待下一条指令",
    thinking: "模型正在处理中",
    done: "本轮完成，短暂展示",
    working: "正在调用工具执行",
    waiting: "需要授权或回答",
    error: "任务执行出错",
  };

  function $(id) {
    return document.getElementById(id);
  }

  function make(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function errorText(error) {
    if (error instanceof Error) return error.message;
    return String(error || "未知错误");
  }

  function setSaveStatus(text, state) {
    var node = $("save-status");
    if (!node) return;
    node.textContent = text;
    node.dataset.state = state || "saved";
  }

  function showToast(message) {
    var node = $("toast");
    if (!node) return;
    node.textContent = message;
    node.hidden = false;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(function () {
      node.hidden = true;
      toastTimer = null;
    }, 2400);
  }

  function setUploadStatus(text, kind) {
    var node = $("upload-status");
    if (!node) return;
    node.textContent = text;
    node.className = "upload-status" + (kind ? " is-" + kind : "");
  }

  // ---- Saving: a 120ms debounce, serialized requests, and a 120ms settle helper ----

  function enqueueLatestSave() {
    var rev = revision;
    var snapshot = JSON.parse(JSON.stringify(settings));
    var task = saveChain.catch(function () {}).then(async function () {
      try {
        await VP.invoke("update_settings", { "new": snapshot });
        savedRevision = Math.max(savedRevision, rev);
        if (revision === rev) setSaveStatus("已保存", "saved");
      } catch (error) {
        savedRevision = Math.max(savedRevision, rev);
        if (revision === rev) setSaveStatus("保存失败", "error");
        showToast("保存失败：" + errorText(error));
        throw error;
      }
    });
    saveChain = task.catch(function () {});
    return task;
  }

  function queueSave() {
    if (!settings) return;
    revision += 1;
    setSaveStatus("保存中", "saving");
    if (pendingTimer) clearTimeout(pendingTimer);
    pendingTimer = setTimeout(function () {
      pendingTimer = null;
      enqueueLatestSave();
    }, 120);
  }

  async function settleSaves() {
    if (pendingTimer) {
      clearTimeout(pendingTimer);
      pendingTimer = null;
      enqueueLatestSave();
    }
    await saveChain;
    if (revision > savedRevision) {
      enqueueLatestSave();
      await saveChain;
    }
    await saveChain;
  }

  function acceptBackendSettings(next) {
    settings = next;
    if (pendingTimer) {
      clearTimeout(pendingTimer);
      pendingTimer = null;
    }
    revision += 1;
    savedRevision = revision;
  }

  // ---- Rendering ----

  function renderBrand() {
    var mount = $("brand-pet");
    if (!mount || !settings) return;
    mount.replaceChildren(VP.buildSprite(settings, settings.active_pet || "cat", "idle", 66));
  }

  function selectPet(id) {
    if (!settings) return;
    cancelDeleteState();
    if (settings.active_pet === id) {
      renderPetGrid();
      renderCustomEditor();
      return;
    }
    settings.active_pet = id;
    previewState = "idle";
    renderPetGrid();
    renderCustomEditor();
    renderBrand();
    queueSave();
  }

  function renderPetGrid() {
    var grid = $("pet-grid");
    if (!grid) return;
    grid.replaceChildren();
    var entries = VP.BUILTINS.map(function (pet) {
      return { id: pet.id, name: pet.name, custom: false };
    });
    (settings.pets || []).forEach(function (pet) {
      entries.push({ id: pet.id, name: pet.name, custom: true });
    });
    entries.forEach(function (entry) {
      var card = make("button", "pet-card" + (settings.active_pet === entry.id ? " is-active" : ""));
      card.type = "button";
      card.dataset.petId = entry.id;
      card.setAttribute("aria-pressed", settings.active_pet === entry.id ? "true" : "false");
      card.title = entry.name;
      card.appendChild(make("span", "pet-card-check", "✓")).setAttribute("aria-hidden", "true");
      var preview = make("span", "pet-card-sprite");
      preview.appendChild(VP.buildSprite(settings, entry.id, "idle", 73));
      card.appendChild(preview);
      card.appendChild(make("span", "pet-card-name", entry.name));
      card.appendChild(make("span", "pet-card-tag" + (entry.custom ? " custom" : ""), entry.custom ? "自定义" : "内置"));
      card.addEventListener("click", function () {
        selectPet(entry.id);
      });
      grid.appendChild(card);
    });
    $("pet-count").textContent = entries.length + " 个";
  }

  function currentCustomPet() {
    if (!settings) return null;
    if ((VP.BUILTINS || []).some(function (pet) { return pet.id === settings.active_pet; })) return null;
    return (settings.pets || []).find(function (pet) { return pet.id === settings.active_pet; }) || null;
  }

  function refreshCustomPreview(mount, pet) {
    if (!mount || !pet) return;
    mount.replaceChildren(VP.buildSprite(settings, pet.id, previewState, 124));
  }

  function cancelDeleteState() {
    var hadArmed = deleteArmedId !== null;
    deleteArmedId = null;
    if (deleteTimer) {
      clearTimeout(deleteTimer);
      deleteTimer = null;
    }
    if (hadArmed) {
      var button = $("delete-pet");
      if (button) {
        button.disabled = false;
        button.textContent = "删除宠物";
        button.classList.remove("is-armed");
      }
    }
  }

  function armDelete(pet, button) {
    deleteArmedId = pet.id;
    if (deleteTimer) clearTimeout(deleteTimer);
    button.classList.add("is-armed");
    button.textContent = "再点一次确认删除";
    deleteTimer = setTimeout(function () {
      deleteTimer = null;
      if (deleteArmedId !== pet.id) return;
      deleteArmedId = null;
      if (button.isConnected) {
        button.textContent = "删除宠物";
        button.classList.remove("is-armed");
      }
    }, 3000);
  }

  async function deleteCustomPet(pet, button) {
    if (deleteArmedId !== pet.id) {
      armDelete(pet, button);
      return;
    }
    if (deleteTimer) {
      clearTimeout(deleteTimer);
      deleteTimer = null;
    }
    deleteArmedId = null;
    button.disabled = true;
    button.textContent = "正在删除…";
    button.classList.remove("is-armed");
    try {
      await settleSaves();
      await VP.invoke("delete_pet", { id: pet.id });
      var state = await VP.invoke("get_state");
      acceptBackendSettings(state.settings);
      cancelDeleteState();
      renderEverything();
      setSaveStatus("已保存", "saved");
      setUploadStatus("已删除「" + pet.name + "」。", "ok");
      showToast("已删除「" + pet.name + "」");
    } catch (error) {
      if (button.isConnected) {
        button.disabled = false;
        button.textContent = "删除宠物";
      }
      setUploadStatus("删除失败：" + errorText(error), "error");
      showToast("删除失败");
    }
  }

  function renderCustomEditor() {
    var editor = $("custom-editor");
    if (!editor) return;
    var pet = currentCustomPet();
    if (!pet) {
      editor.hidden = true;
      editor.replaceChildren();
      return;
    }
    editor.hidden = false;
    editor.replaceChildren();

    var head = make("div", "custom-editor-head");
    var headCopy = make("div");
    headCopy.appendChild(make("h3", "", pet.name));
    headCopy.appendChild(make("p", "", "自定义宠物 · " + String(pet.ext || "png").toUpperCase() + " · 为每个状态挑一段专属动画，再调一下速度。"));
    head.appendChild(headCopy);
    var deleteButton = make("button", "danger-button" + (deleteArmedId === pet.id ? " is-armed" : ""));
    deleteButton.id = "delete-pet";
    deleteButton.type = "button";
    deleteButton.textContent = deleteArmedId === pet.id ? "再点一次确认删除" : "删除宠物";
    deleteButton.addEventListener("click", function () {
      deleteCustomPet(pet, deleteButton);
    });
    head.appendChild(deleteButton);
    editor.appendChild(head);

    var body = make("div", "custom-editor-body");
    var previewBox = make("div", "custom-preview-box");
    var mount = make("div", "custom-preview-mount");
    mount.id = "custom-preview-mount";
    refreshCustomPreview(mount, pet);
    previewBox.appendChild(mount);
    var previewLine = make("label", "preview-state");
    previewLine.appendChild(make("span", "", "预览状态"));
    var stateSelect = document.createElement("select");
    stateSelect.id = "preview-state";
    stateSelect.setAttribute("aria-label", "预览状态");
    VP.STATE_KEYS.forEach(function (state) {
      var option = document.createElement("option");
      option.value = state;
      option.textContent = VP.STATE_LABELS[state] || state;
      stateSelect.appendChild(option);
    });
    stateSelect.value = previewState;
    stateSelect.addEventListener("change", function () {
      previewState = stateSelect.value;
      refreshCustomPreview(mount, currentCustomPet() || pet);
      renderBrand();
    });
    previewLine.appendChild(stateSelect);
    previewBox.appendChild(previewLine);
    body.appendChild(previewBox);

    var animEditor = make("div", "anim-editor");
    var speedRow = make("div", "speed-row");
    var speedLabel = make("label", "", "动画速度");
    speedLabel.htmlFor = "custom-speed";
    speedRow.appendChild(speedLabel);
    var speed = document.createElement("input");
    speed.type = "range";
    speed.id = "custom-speed";
    speed.min = "0.25";
    speed.max = "3";
    speed.step = "0.05";
    speed.value = String(pet.speed);
    speed.setAttribute("aria-label", "动画速度");
    var speedOutput = make("output", "speed-output", Number(pet.speed).toFixed(2) + "×");
    speedOutput.htmlFor = "custom-speed";
    speed.addEventListener("input", function () {
      var current = currentCustomPet();
      if (!current) return;
      current.speed = Math.max(0.25, Math.min(3, Number(speed.value) || 1));
      speedOutput.textContent = current.speed.toFixed(2) + "×";
      refreshCustomPreview(mount, current);
      renderBrand();
      queueSave();
    });
    speedRow.appendChild(speed);
    speedRow.appendChild(speedOutput);
    animEditor.appendChild(speedRow);

    var animList = make("div", "anim-list");
    VP.STATE_KEYS.forEach(function (state) {
      var row = make("label", "anim-row");
      var rowLabel = make("span", "anim-row-label");
      var dot = make("span", "state-dot");
      dot.dataset.state = state;
      dot.setAttribute("aria-hidden", "true");
      rowLabel.appendChild(dot);
      rowLabel.appendChild(make("span", "", VP.STATE_LABELS[state] || state));
      row.appendChild(rowLabel);
      var select = document.createElement("select");
      select.className = "anim-select";
      select.dataset.state = state;
      select.setAttribute("aria-label", (VP.STATE_LABELS[state] || state) + " 状态动画");
      VP.ANIMS.forEach(function (anim) {
        var option = document.createElement("option");
        option.value = anim.id;
        option.textContent = anim.label;
        select.appendChild(option);
      });
      select.value = (pet.anims && pet.anims[state]) || VP.DEFAULT_ANIMS[state];
      select.addEventListener("change", function () {
        var current = currentCustomPet();
        if (!current) return;
        if (!current.anims) current.anims = {};
        current.anims[state] = select.value;
        previewState = state;
        if (stateSelect.value !== state) stateSelect.value = state;
        refreshCustomPreview(mount, current);
        renderBrand();
        queueSave();
      });
      row.appendChild(select);
      animList.appendChild(row);
    });
    animEditor.appendChild(animList);
    body.appendChild(animEditor);
    editor.appendChild(body);
  }

  function renderGeneralControls() {
    if (!settings) return;
    $("pet-size").value = String(settings.pet_size);
    $("pet-size-value").textContent = settings.pet_size + " px";
    $("pet-opacity").value = String(settings.opacity);
    $("pet-opacity-value").textContent = Math.round(Number(settings.opacity) * 100) + "%";
    $("setting-visible").checked = Boolean(settings.visible);
    $("setting-simple-mode").checked = Boolean(settings.simple_mode);
    $("setting-notify").checked = Boolean(settings.notify);
    $("setting-click-through").checked = Boolean(settings.click_through);
  }

  function renderSourceControls() {
    if (!settings) return;
    $("source-claude").checked = Boolean(settings.sources.claude);
    $("source-codex").checked = Boolean(settings.sources.codex);
    $("source-swork").checked = Boolean(settings.sources.swork);
    $("source-deepseek").checked = Boolean(settings.sources.deepseek);
  }

  function renderEverything() {
    if (!settings) return;
    renderBrand();
    renderPetGrid();
    renderCustomEditor();
    renderGeneralControls();
    renderSourceControls();
  }

  function applyIncomingSettings(next) {
    var activeChanged = !settings || settings.active_pet !== next.active_pet;
    settings = next;
    if (activeChanged) cancelDeleteState();
    renderEverything();
  }

  // ---- Static integration content ----

  function renderStateList() {
    var list = $("state-list");
    if (!list) return;
    list.replaceChildren();
    STATE_ORDER.forEach(function (state, index) {
      var item = make("div", "state-item");
      var dot = make("span", "state-dot");
      dot.dataset.state = state;
      dot.setAttribute("aria-hidden", "true");
      item.appendChild(dot);
      var copy = make("div", "state-description");
      var line = make("div", "state-name-line");
      line.appendChild(make("span", "state-name", VP.STATE_LABELS[state] || state));
      line.appendChild(make("span", "state-priority", "P" + (index + 1)));
      copy.appendChild(line);
      copy.appendChild(make("p", "", STATE_DESCRIPTIONS[state] || ""));
      item.appendChild(copy);
      list.appendChild(item);
    });
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(function () { return true; }).catch(function () {
        return legacyCopy(text);
      });
    }
    return Promise.resolve(legacyCopy(text));
  }

  function legacyCopy(text) {
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    area.style.top = "0";
    document.body.appendChild(area);
    area.select();
    var ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (error) {
      ok = false;
    }
    area.remove();
    return ok;
  }

  function renderHookList() {
    var list = $("hook-list");
    if (!list) return;
    list.replaceChildren();
    var hookUrl = "http://127.0.0.1:" + hookPort + "/hook?agent=deepseek";
    var items = [
      {
        title: "1 · 安装 Host 插件（在项目目录执行）",
        command: "dsh plugin --profile desktop add ./dsh-plugin",
        copied: "已复制插件安装命令",
      },
      {
        title: "2 · 本机 Hook 端点（调试用）",
        command: "curl -s -X POST '" + hookUrl + "' -H 'Content-Type: application/json' --data-binary @-",
        copied: "已复制 DeepSeek Harness Hook 命令",
      },
    ];
    items.forEach(function (entry) {
      var item = make("div", "hook-item");
      var head = make("div", "hook-head");
      head.appendChild(make("strong", "", entry.title));
      var copyButton = make("button", "copy-button", "复制命令");
      copyButton.type = "button";
      copyButton.addEventListener("click", function () {
        copyText(entry.command).then(function (ok) {
          if (!ok) {
            copyButton.textContent = "复制失败";
            showToast("复制失败，请手动选择命令文本");
          } else {
            copyButton.textContent = "已复制";
            copyButton.classList.add("is-copied");
            showToast(entry.copied);
            setTimeout(function () {
              if (!copyButton.isConnected) return;
              copyButton.textContent = "复制命令";
              copyButton.classList.remove("is-copied");
            }, 1500);
          }
        });
      });
      head.appendChild(copyButton);
      item.appendChild(head);
      item.appendChild(make("pre", "", entry.command));
      list.appendChild(item);
    });
    var foot = make("p", "hook-foot");
    foot.textContent = "安装后打开 DeepSeek Harness 的「插件」页，确认「Vibe Pet 状态同步」已启用。插件只在本机发送状态。";
    list.appendChild(foot);
  }

  // ---- Tabs and events ----

  function updateTabHeader(tab) {
    var meta = TABS[tab] || TABS.pets;
    $("page-eyebrow").textContent = meta.eyebrow;
    $("page-title").textContent = meta.title;
    $("page-subtitle").textContent = meta.subtitle;
  }

  function setActiveTab(tab) {
    if (!TABS[tab]) return;
    if (tab !== activeTab) cancelDeleteState();
    activeTab = tab;
    document.querySelectorAll(".tab-button").forEach(function (button) {
      var selected = button.dataset.tab === tab;
      button.classList.toggle("is-active", selected);
      button.setAttribute("aria-selected", selected ? "true" : "false");
    });
    document.querySelectorAll(".tab-panel").forEach(function (panel) {
      panel.hidden = panel.dataset.tab !== tab;
    });
    updateTabHeader(tab);
    $("main-scroll").scrollTop = 0;
  }

  function validateFile(file) {
    var allowed = ["image/png", "image/jpeg", "image/webp", "image/gif"];
    var extension = String(file.name || "").toLowerCase().split(".").pop();
    var typeOk = allowed.indexOf(file.type) !== -1 ||
      (!file.type && ["png", "jpg", "jpeg", "webp", "gif"].indexOf(extension) !== -1);
    if (!typeOk) return "仅支持 PNG、JPG、WebP 或 GIF 图片。";
    if (file.size > 10 * 1024 * 1024) return "图片不能超过 10MB。";
    if (file.size === 0) return "图片为空。";
    return null;
  }

  function fileToDataURL(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onload = function () { resolve(String(reader.result || "")); };
      reader.onerror = function () { reject(new Error("无法读取图片文件")); };
      reader.readAsDataURL(file);
    });
  }

  async function uploadFile(file) {
    if (!file || uploadBusy) return;
    var invalid = validateFile(file);
    if (invalid) {
      setUploadStatus(invalid, "error");
      showToast(invalid);
      return;
    }
    uploadBusy = true;
    var zone = $("drop-zone");
    var fileInput = $("file-input");
    zone.classList.add("is-busy");
    setUploadStatus("正在处理图片，请稍候…", "busy");
    try {
      await settleSaves();
      var data = await fileToDataURL(file);
      var typedName = $("upload-name").value.trim();
      var fallbackName = String(file.name || "我的宠物").replace(/\.[^.]+$/, "");
      var result = await VP.invoke("import_pet", {
        dataBase64: data,
        fileName: file.name,
        name: typedName || fallbackName || "我的宠物",
        removeBg: Boolean($("remove-bg").checked),
      });
      acceptBackendSettings(result);
      previewState = "idle";
      $("upload-name").value = "";
      renderEverything();
      setSaveStatus("已保存", "saved");
      setUploadStatus("已生成自定义宠物，并设为当前宠物。", "ok");
      showToast("新伙伴已就位");
    } catch (error) {
      var message = "导入失败：" + errorText(error);
      setUploadStatus(message, "error");
      showToast("导入失败");
    } finally {
      uploadBusy = false;
      zone.classList.remove("is-busy");
      if (fileInput) fileInput.value = "";
    }
  }

  function bindEvents() {
    document.querySelectorAll(".tab-button").forEach(function (button) {
      button.addEventListener("click", function () {
        setActiveTab(button.dataset.tab);
      });
    });

    document.addEventListener("pointerdown", function (event) {
      if (event.target instanceof HTMLInputElement && event.target.type === "range") {
        sliderDragging = true;
      }
    });
    function releaseSlider() {
      sliderDragging = false;
    }
    window.addEventListener("pointerup", releaseSlider);
    window.addEventListener("pointercancel", releaseSlider);
    window.addEventListener("blur", releaseSlider);
    window.addEventListener("mouseup", releaseSlider);

    $("pet-size").addEventListener("input", function (event) {
      var value = Math.max(64, Math.min(320, Math.round(Number(event.target.value) || 120)));
      settings.pet_size = value;
      $("pet-size-value").textContent = value + " px";
      queueSave();
    });
    $("pet-opacity").addEventListener("input", function (event) {
      var value = Math.max(0.3, Math.min(1, Math.round((Number(event.target.value) || 1) * 100) / 100));
      settings.opacity = value;
      $("pet-opacity-value").textContent = Math.round(value * 100) + "%";
      queueSave();
    });
    $("setting-visible").addEventListener("change", function (event) {
      settings.visible = Boolean(event.target.checked);
      queueSave();
    });
    $("setting-simple-mode").addEventListener("change", function (event) {
      settings.simple_mode = Boolean(event.target.checked);
      queueSave();
    });
    $("setting-notify").addEventListener("change", function (event) {
      settings.notify = Boolean(event.target.checked);
      queueSave();
    });
    $("setting-click-through").addEventListener("change", function (event) {
      settings.click_through = Boolean(event.target.checked);
      queueSave();
    });
    [["source-deepseek", "deepseek"], ["source-claude", "claude"], ["source-codex", "codex"], ["source-swork", "swork"]].forEach(function (entry) {
      $(entry[0]).addEventListener("change", function (event) {
        settings.sources[entry[1]] = Boolean(event.target.checked);
        queueSave();
      });
    });

    $("quit-app").addEventListener("click", async function () {
      var button = $("quit-app");
      button.disabled = true;
      try {
        await settleSaves();
        await VP.invoke("quit_app");
      } catch (error) {
        button.disabled = false;
        showToast("退出失败：" + errorText(error));
      }
    });

    $("drop-zone").addEventListener("click", function () {
      if (!uploadBusy) $("file-input").click();
    });
    $("drop-zone").addEventListener("keydown", function (event) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        if (!uploadBusy) $("file-input").click();
      }
    });
    $("file-input").addEventListener("change", function (event) {
      var file = event.target.files && event.target.files[0];
      if (file) uploadFile(file);
    });

    window.addEventListener("dragenter", function (event) {
      event.preventDefault();
      dragDepth += 1;
      $("drop-zone").classList.add("is-dragging");
    });
    window.addEventListener("dragover", function (event) {
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    });
    window.addEventListener("dragleave", function (event) {
      event.preventDefault();
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) $("drop-zone").classList.remove("is-dragging");
    });
    window.addEventListener("drop", function (event) {
      event.preventDefault();
      dragDepth = 0;
      $("drop-zone").classList.remove("is-dragging");
      var files = event.dataTransfer && event.dataTransfer.files;
      if (files && files.length) uploadFile(files[0]);
    });
  }

  async function init() {
    bindEvents();
    try {
      var state = await VP.invoke("get_state");
      settings = state.settings;
      hookPort = state.hook_port || 47821;
      version = state.version || "0.1.1";
      $("version").textContent = "v" + version;
      revision = 1;
      savedRevision = 1;
      renderStateList();
      renderHookList();
      setActiveTab("pets");
      renderEverything();
      setSaveStatus("已同步", "saved");
    } catch (error) {
      setSaveStatus("加载失败", "error");
      showToast("加载设置失败：" + errorText(error));
      return;
    }

    await VP.listen("settings", function (event) {
      if (!event.payload) return;
      if (sliderDragging || pendingTimer || revision > savedRevision) return;
      applyIncomingSettings(event.payload);
      setSaveStatus("已保存", "saved");
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
