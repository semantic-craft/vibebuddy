// OpenCode 2.x native events; no package installation or transcript reads.
import { Plugin } from "@opencode/plugin";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
export default Plugin.define({
  id: "sonori.completion",
  setup(ctx) {
    const controller = new AbortController(), sessions = new Map(), pending = new Set();
    const send = async (id, state, timestamp) => {
      try {
        const token = readFileSync(process.env.SONORI_HOOK_TOKEN_FILE ?? `${homedir()}/Library/Application Support/Sonori/hook-token`, "utf8").trim();
        if (token.length < 32 || token.length > 256) return;
        await fetch(`http://127.0.0.1:${process.env.SONORI_HOOK_PORT ?? "9876"}/hook?agent=opencode`, {
          method: "POST", headers: {authorization: `Bearer ${token}`, "content-type": "application/json"},
          body: JSON.stringify({hook_event_name: "Stop", session_id: id, completion_id: state.message,
            last_assistant_message: state.text, requirement_context: state.context,
            cwd: state.directory, timestamp: new Date(timestamp).toISOString()}),
          signal: AbortSignal.timeout(2000)
        });
      } catch { /* fail open; no private text/token logs */ }
    };
    void (async () => {
      try {
        for await (const event of ctx.event.subscribe({signal: controller.signal})) {
          const id = event.data?.sessionID;
          if (!id || (event.location?.directory && event.location.directory !== ctx.location.directory)) continue;
          const data = event.data;
          if (event.type === "session.inbox.enqueued" && data.item?.type === "user") {
            if (sessions.size >= 64 && !sessions.has(id)) sessions.delete(sessions.keys().next().value);
            sessions.set(id, {context: String(data.item.payload?.text ?? "").slice(0, 16384), directory: event.location?.directory ?? ctx.location.directory, text: ""});
          }
          const state = sessions.get(id);
          if (!state) continue;
          if (event.type === "session.step.started") {
            state.message = data.assistantMessageID; state.text = ""; state.finished = false; state.oversized = false;
          }
          if (event.type === "session.text.ended" && data.assistantMessageID === state.message && !state.oversized) {
            const text = state.text + (state.text ? "\n" : "") + String(data.text ?? "");
            state.oversized = Buffer.byteLength(text) > 256 * 1024;
            state.text = state.oversized ? "" : text;
          }
          if (event.type === "session.step.ended" && data.assistantMessageID === state.message) state.finished = data.finish === "stop";
          if (event.type === "session.execution.succeeded") {
            sessions.delete(id);
            if (!state.finished || state.oversized || !state.text.trim() || !state.message || pending.size >= 4) continue;
            const task = send(id, state, event.created); pending.add(task);
            void task.finally(() => pending.delete(task));
          }
          if (["session.execution.failed", "session.execution.interrupted", "session.deleted"].includes(event.type)) sessions.delete(id);
        }
      } catch { /* runtime shutdown */ }
    })();
    return async () => { controller.abort(); sessions.clear(); await Promise.allSettled([...pending]); };
  }
});
