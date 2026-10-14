// Sonori-owned OpenCode plugin. The legacy VibeBuddy plugin's idle payload has
// no final text: use the local OpenCode SDK to include the actual final message.
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
export const Sonori = async ({ client, directory }) => {
  const pending = new Set();
  return { event: async ({ event }) => {
    if (event?.type !== "session.idle") return;
    const id = event.properties?.sessionID;
    if (!id || pending.has(id) || pending.size >= 4) return;
    pending.add(id);
    try {
      const response = await client.session.messages({ path: { id }, query: { limit: 20 }, signal: AbortSignal.timeout(3000) });
      const messages = response.data ?? response;
      if (!Array.isArray(messages)) return;
      const final = [...messages].reverse().find(m => m.info?.role === "assistant" && m.info?.time?.completed);
      if (!final?.info?.id) return;
      const text = (final.parts ?? []).filter(p => p.type === "text").map(p => p.text ?? "").join("\n");
      if (!text.trim() || Buffer.byteLength(text) > 256 * 1024) return;
      const prompt = [...messages].reverse().find(m => m.info?.role === "user");
      const context = (prompt?.parts ?? []).filter(p => p.type === "text").map(p => p.text ?? "").join("\n").slice(0, 16384);
      const token = readFileSync(process.env.SONORI_HOOK_TOKEN_FILE ?? `${homedir()}/Library/Application Support/Sonori/hook-token`, "utf8").trim();
      if (token.length < 32 || token.length > 256) return;
      await fetch(`http://127.0.0.1:${process.env.SONORI_HOOK_PORT ?? "9876"}/hook?agent=opencode`, {
        method: "POST", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
        body: JSON.stringify({ hook_event_name: "Stop", session_id: id, completion_id: final.info.id,
          last_assistant_message: text, requirement_context: context, cwd: directory,
          timestamp: new Date(final.info.time.completed).toISOString() }), signal: AbortSignal.timeout(2000)
      });
    } catch { /* fail open; do not log private messages or credentials */ }
    finally { pending.delete(id); }
  }};
};
