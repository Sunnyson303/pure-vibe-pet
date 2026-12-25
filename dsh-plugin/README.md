# Vibe Pet status sync

DeepSeek Harness Host plugin for [Vibe Pet](../../README.md). It forwards the live state of Harness sessions to the local Vibe Pet desktop companion so the pet can show thinking, working, waiting for approval, done and error states.

## Install

From the Vibe Pet repository:

```bash
dsh plugin --profile desktop add ./dsh-plugin
```

Or add the local `dsh-plugin` directory in DeepSeek Harness → Plugins. The plugin appears as **Vibe Pet 状态同步** and is enabled for every session in the profile. Restarting Harness is not required when the profile supports live composition.

## What is sent

The bridge sends small status payloads to `127.0.0.1:47821/hook?agent=deepseek`:

- session id and working directory
- first user prompt, truncated to 120 characters, as the session title
- the current tool name and a short argument summary
- turn, tool, approval and error transitions

It only uses the local loopback endpoint. It does not upload conversation content, write files, run commands, or change agent decisions. If Vibe Pet is closed, posts fail quietly and Harness continues normally.

The bridge mirrors tool call, approval asked/decided, user prompt and turn end events. Approvals appear as「等待授权」and `ask_user_question` appears as「等待你回答」.
