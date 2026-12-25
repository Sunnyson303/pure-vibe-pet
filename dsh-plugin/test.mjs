import assert from "node:assert/strict";
import { createServer } from "node:http";
import test from "node:test";
import { createBridge, __test } from "./bridge.js";

function harness() {
  const posts = [];
  const bridge = createBridge({ post: async (payload) => { posts.push(payload); } });
  const session = { id: "session-1", header: { cwd: "/tmp/dsh-demo" } };
  const event = (type, data = {}) => bridge.handleSessionEvent(session, { type, data });
  return { posts, bridge, session, event };
}

test("a first prompt starts thinking with the prompt as the title", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", {
    role: "user",
    content: [{ type: "text", text: "Fix the failing test\nplease" }],
    source: { kind: "user" },
  });
  await h.bridge.flush();
  assert.equal(h.posts.length, 1);
  assert.equal(h.posts[0].hook_event_name, "UserPromptSubmit");
  assert.equal(h.posts[0].session_id, "session-1");
  assert.equal(h.posts[0].cwd, "/tmp/dsh-demo");
  assert.equal(h.posts[0].title, "Fix the failing test please");
});

test("tool calls and tool results become working then thinking", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", { content: [{ type: "text", text: "Run it" }] });
  h.event("tool/call", { name: "bash", arguments: "{\"command\":\"echo hi\\nls\"}" });
  h.event("tool/result", {});
  await h.bridge.flush();
  const names = h.posts.map((p) => p.hook_event_name);
  assert.deepEqual(names, ["UserPromptSubmit", "PreToolUse", "PostToolUse"]);
  assert.equal(h.posts[1].detail, "bash echo hi ls");
  assert.equal(h.posts[1].tool_name, "bash");
});

test("approval asked and decided map to waiting and working", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", { content: [{ type: "text", text: "Ask first" }] });
  h.event("tool/call", { name: "bash", arguments: { command: "rm file" } });
  h.event("approval/asked", { toolName: "bash" });
  h.event("approval/decided", { outcome: "allowed-once" });
  await h.bridge.flush();
  assert.equal(h.posts.length, 4);
  assert.equal(h.posts[2].hook_event_name, "PermissionRequest");
  assert.equal(h.posts[2].detail, "等待授权 bash");
  assert.equal(h.posts[3].hook_event_name, "PreToolUse");
  assert.equal(h.posts[3].detail, "bash rm file");
});

test("rejected approvals return to thinking", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", { content: [{ type: "text", text: "Ask first" }] });
  h.event("approval/asked", { toolName: "bash" });
  h.event("approval/decided", { outcome: "rejected" });
  await h.bridge.flush();
  assert.equal(h.posts.at(-1).hook_event_name, "PostToolUse");
});

test("ask_user_question waits for an answer", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", { content: [{ type: "text", text: "Ask me" }] });
  h.event("tool/call", { name: "ask_user_question", arguments: "{}" });
  await h.bridge.flush();
  const last = h.posts.at(-1);
  assert.equal(last.hook_event_name, "PermissionRequest");
  assert.equal(last.detail, "等待你回答");
});

test("turn completion, cancellation and errors send matching events", async () => {
  for (const [reason, expected] of [
    [{ kind: "completed" }, "Stop"],
    [{ kind: "aborted" }, "Idle"],
    [{ kind: "error", error: { message: "network down" } }, "Error"],
  ]) {
    const h = harness();
    h.event("turn/start", { turn: 1 });
    h.event("user/message", { content: [{ type: "text", text: "Go" }] });
    h.event("turn/end", { turn: 1, reason });
    await h.bridge.flush();
    const last = h.posts.at(-1);
    assert.equal(last.hook_event_name, expected);
    if (expected === "Error") assert.equal(last.message, "network down");
  }
});

test("subsequent user messages in a turn do not reset the turn timer", async () => {
  const h = harness();
  h.event("turn/start", { turn: 1 });
  h.event("user/message", { content: [{ type: "text", text: "First" }] });
  h.event("user/message", { content: [{ type: "text", text: "Steering" }] });
  await h.bridge.flush();
  assert.equal(h.posts.filter((p) => p.hook_event_name === "UserPromptSubmit").length, 1);
});

test("tool summary uses recognized argument fields", () => {
  assert.equal(__test.summarizeTool("read", { file_path: "/tmp/a.txt" }), "read /tmp/a.txt");
  assert.equal(__test.summarizeTool("grep", { pattern: "TODO" }), "grep TODO");
  assert.equal(__test.summarizeTool("bash", "not json"), "bash not json");
  assert.equal(__test.summarizeTool("apply_patch", { input: "raw" }), "apply_patch");
  assert.equal(__test.extractText([{ type: "text", text: "a" }, { type: "image" }]), "a");
});

test("the real loopback transport posts to the deepseek hook endpoint", async () => {
  const received = [];
  const server = createServer((req, res) => {
    let body = "";
    req.setEncoding("utf8");
    req.on("data", (chunk) => { body += chunk; });
    req.on("end", () => {
      received.push({ method: req.method, url: req.url, body: JSON.parse(body) });
      res.writeHead(204, { "Content-Length": 0 });
      res.end();
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    const port = server.address().port;
    const bridge = createBridge({ port });
    const session = { id: "transport-session", header: { cwd: "/tmp/transport" } };
    bridge.handleSessionEvent(session, { type: "turn/start", data: { turn: 1 } });
    bridge.handleSessionEvent(session, {
      type: "user/message",
      data: { content: [{ type: "text", text: "Hello over loopback" }] },
    });
    await bridge.flush();
    assert.equal(received.length, 1);
    assert.equal(received[0].method, "POST");
    assert.equal(received[0].url, "/hook?agent=deepseek");
    assert.equal(received[0].body.hook_event_name, "UserPromptSubmit");
    assert.equal(received[0].body.title, "Hello over loopback");
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});
