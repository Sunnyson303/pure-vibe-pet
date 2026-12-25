import { createBridge } from "./bridge.js";

/**
 * Host-only bridge from DeepSeek Harness session events to Vibe Pet's local
 * HTTP hook. No service is required, so this stays active in every profile.
 */
export function apply(ctx, config = {}) {
  const bridge = createBridge({ port: config.port });
  ctx.on("session/event", (session, event) => {
    bridge.handleSessionEvent(session, event);
  });
  ctx.on("session/disposed", (session) => {
    bridge.handleSessionDisposed(session);
  });
}
