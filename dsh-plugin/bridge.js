import { request } from "node:http";

const HOST = "127.0.0.1";
const DEFAULT_PORT = 47821;
const HOOK_PATH = "/hook?agent=deepseek";
const MAX_DETAIL = 200;
const MAX_TITLE = 120;

function clean(value, max) {
  return String(value == null ? "" : value).replace(/\s+/g, " ").trim().slice(0, max);
}

function extractText(content) {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content
    .filter((block) => block && block.type === "text" && typeof block.text === "string")
    .map((block) => block.text)
    .join("\n");
}

function parseArguments(raw) {
  if (raw && typeof raw === "object") return raw;
  if (typeof raw !== "string") return {};
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function summarizeTool(name, raw) {
  const tool = clean(name, 80) || "tool";
  const args = parseArguments(raw);
  let summary = "";
  for (const key of ["command", "cmd", "file_path", "path", "pattern", "query", "url", "description"]) {
    const value = args[key];
    if (typeof value === "string" && value.trim()) {
      summary = value;
      break;
    }
    if (Array.isArray(value) && value.length) {
      summary = value.map(String).join(" ");
      break;
    }
  }
  if (!summary && /^(bash|shell|exec|exec_command)/i.test(tool) && typeof raw === "string") {
    summary = raw;
  }
  const line = clean(summary, 180);
  return line ? clean(`${tool} ${line}`, MAX_DETAIL) : tool;
}

function postToVibePet(payload, port) {
  const body = JSON.stringify(payload);
  return new Promise((resolve) => {
    let finished = false;
    let timer = null;
    const finish = () => {
      if (finished) return;
      finished = true;
      if (timer) clearTimeout(timer);
      resolve();
    };
    let req;
    try {
      req = request(
        {
          host: HOST,
          port,
          path: HOOK_PATH,
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            "Content-Length": Buffer.byteLength(body),
          },
          timeout: 900,
        },
        (res) => {
          res.resume();
          res.on("end", finish);
          res.on("close", finish);
          res.on("error", finish);
        },
      );
    } catch {
      finish();
      return;
    }
    timer = setTimeout(() => {
      req.destroy();
      finish();
    }, 1000);
    timer.unref?.();
    req.on("error", finish);
    req.on("timeout", () => {
      req.destroy();
      finish();
    });
    req.end(body);
  });
}

/**
 * The bridge keeps only tiny in-memory metadata (cwd, title and the current
 * tool) to give Vibe Pet useful labels. Conversation content is never stored
 * or sent; the title is the first user prompt, capped at 120 characters.
 * Requests are fire-and-forget and serialized per session so state changes
 * arrive in event order even when Vibe Pet is closed.
 */
export function createBridge(options = {}) {
  const port = Number.isInteger(options.port) && options.port > 0 ? options.port : DEFAULT_PORT;
  const post = typeof options.post === "function"
    ? options.post
    : (payload) => postToVibePet(payload, port);
  const sessions = new Map();
  const queues = new Map();
  let disposed = false;

  function metadata(session) {
    const id = String(session && session.id != null ? session.id : "");
    if (!id) return null;
    let state = sessions.get(id);
    if (!state) {
      state = {
        cwd: "",
        title: "",
        pendingTurn: null,
        promptSent: false,
        lastTool: "",
        lastDetail: "",
        approvalTool: "",
        approvalDetail: "",
      };
      sessions.set(id, state);
    }
    const cwd = session && session.header && session.header.cwd;
    if (typeof cwd === "string" && cwd.trim()) state.cwd = cwd;
    return { id, state };
  }

  function enqueue(payload) {
    if (disposed) return;
    const key = payload.session_id;
    const previous = queues.get(key) || Promise.resolve();
    const next = previous.catch(() => {}).then(() => post(payload)).catch(() => {});
    queues.set(key, next);
    next.then(() => {
      if (queues.get(key) === next) queues.delete(key);
    });
  }

  function send(meta, eventName, extra = {}) {
    if (!meta) return;
    const { id, state } = meta;
    const payload = {
      session_id: id,
      hook_event_name: eventName,
      ...extra,
    };
    if (state.cwd) payload.cwd = state.cwd;
    if (state.title && !payload.title) payload.title = state.title;
    enqueue(payload);
  }

  function handleSessionEvent(session, event) {
    if (disposed || !event || typeof event.type !== "string") return;
    try {
      const meta = metadata(session);
      if (!meta) return;
      const { state } = meta;
      const data = event.data && typeof event.data === "object" ? event.data : {};

      switch (event.type) {
        case "turn/start":
          state.pendingTurn = data.turn == null ? true : data.turn;
          state.promptSent = false;
          break;
        case "user/message": {
          const text = extractText(data.content);
          if (text.trim() && !state.title) state.title = clean(text, MAX_TITLE);
          if (state.pendingTurn !== null && !state.promptSent) {
            state.promptSent = true;
            send(meta, "UserPromptSubmit");
          }
          break;
        }
        case "step/start":
          if (state.pendingTurn !== null && !state.promptSent) {
            state.promptSent = true;
            send(meta, "UserPromptSubmit");
          }
          break;
        case "tool/call": {
          const name = clean(data.name, 80) || "tool";
          const detail = summarizeTool(name, data.arguments);
          state.lastTool = name;
          state.lastDetail = detail;
          if (/^(ask_user_question|AskUserQuestion)$/i.test(name)) {
            send(meta, "PermissionRequest", { tool_name: name, detail: "等待你回答" });
          } else {
            send(meta, "PreToolUse", { tool_name: name, detail });
          }
          break;
        }
        case "tool/result":
          send(meta, "PostToolUse", { tool_name: state.lastTool || "tool" });
          break;
        case "approval/asked": {
          const tool = clean(data.toolName, 80) || state.lastTool || "tool";
          state.approvalTool = tool;
          state.approvalDetail = state.lastTool === tool && state.lastDetail ? state.lastDetail : tool;
          send(meta, "PermissionRequest", { tool_name: tool, detail: `等待授权 ${tool}` });
          break;
        }
        case "approval/decided":
          if (data.outcome === "allowed-once") {
            send(meta, "PreToolUse", {
              tool_name: state.approvalTool || state.lastTool || "tool",
              detail: state.approvalDetail || state.lastDetail || state.approvalTool || "tool",
            });
          } else {
            send(meta, "PostToolUse", {
              tool_name: state.approvalTool || state.lastTool || "tool",
            });
          }
          state.approvalTool = "";
          state.approvalDetail = "";
          break;
        case "turn/end": {
          state.pendingTurn = null;
          state.promptSent = false;
          state.approvalTool = "";
          state.approvalDetail = "";
          const kind = data.reason && data.reason.kind;
          if (kind === "error") {
            send(meta, "Error", {
              message: clean(
                data.reason && data.reason.error && data.reason.error.message,
                MAX_DETAIL,
              ) || "任务执行出错",
            });
          } else if (kind === "completed" || kind === "max-tokens") {
            send(meta, "Stop");
          } else {
            send(meta, "Idle");
          }
          break;
        }
        default:
          break;
      }
    } catch {
      // A telemetry bridge must never interfere with a running agent.
    }
  }

  function handleSessionDisposed(session) {
    if (disposed || !session) return;
    try {
      const id = String(session.id == null ? "" : session.id);
      if (!id || !sessions.has(id)) return;
      const meta = { id, state: sessions.get(id) };
      send(meta, "Idle");
      sessions.delete(id);
    } catch {
      // Best-effort cleanup only.
    }
  }

  async function flush() {
    await Promise.all(Array.from(queues.values()));
  }

  function dispose() {
    disposed = true;
    sessions.clear();
  }

  return { handleSessionEvent, handleSessionDisposed, flush, dispose, port };
}

export const __test = { extractText, summarizeTool, clean };
