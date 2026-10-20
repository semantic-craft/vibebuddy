// Contract: deepseek-ai/deepseek-harness 5719020, session/event V4.
// No imports from private runtime modules and no model/provider credentials.
import {readFileSync} from 'node:fs';
import {homedir} from 'node:os';
export const name = 'sonori';
export const inject = ['sessions'];

export function apply(ctx) {
  const states = new Map(), pending = new Set(), queue = [];
  const drain = () => {
    while (pending.size < 4 && queue.length) {
      const task = send(queue.shift()); pending.add(task);
      void task.finally(() => { pending.delete(task); drain(); });
    }
  };
  const textOf = message => (message?.content ?? []).filter(b => b.type === 'text' && typeof b.text === 'string').map(b => b.text).join('\n');
  ctx.on('session/event', (session, event) => {
    // Background children have their own completions; only announce the user's top-level turn.
    if (session.header?.origin === 'subagent') return;
    const id = session.id, data = event.data;
    if (typeof id !== 'string' || !data) return;
    if (event.type === 'turn/start') {
      if (states.size >= 64) states.delete(states.keys().next().value);
      states.set(id, {turn: data.turn, text: ''});
      // The start of the user's turn: Sonori speaks its own short line, so no text travels here.
      post(ctx, queue, drain, {hook_event_name: 'UserPromptSubmit', session_id: id, completion_id: `turn:${data.turn}`,
        timestamp: new Date(event.time).toISOString(), cwd: session.header?.cwd});
    }
    const state = states.get(id);
    if (!state || data.turn !== state.turn) return;
    if (event.type === 'assistant/message') {
      const text = textOf(data.message);
      state.text = data.interrupted || Buffer.byteLength(text) > 256 * 1024 ? '' : text;
    }
    if (event.type !== 'turn/end') return;
    states.delete(id);
    if (data.reason?.kind !== 'completed' || !state.text.trim()) return;
    post(ctx, queue, drain, {hook_event_name: 'Stop', session_id: id, completion_id: `turn:${state.turn}`,
      last_assistant_message: state.text, timestamp: new Date(event.time).toISOString(), cwd: session.header?.cwd});
  });
  ctx.on('session/disposed', session => states.delete(session.id));
  ctx.on('dispose', async () => {states.clear(); while (pending.size) await Promise.allSettled([...pending]);});
}
// Bound memory while allowing bursts of independent turns.
function post(ctx, queue, drain, payload) {
  if (queue.length >= 64) { ctx.logger?.warn('Sonori completion queue is full'); return; }
  queue.push(payload); drain();
}
async function send(payload) {
  try {
    const token = readFileSync(process.env.SONORI_HOOK_TOKEN_FILE ?? `${homedir()}/Library/Application Support/Sonori/hook-token`, 'utf8').trim();
    if (token.length < 32 || token.length > 256) return;
    await fetch(`http://127.0.0.1:${process.env.SONORI_HOOK_PORT ?? '9876'}/hook?agent=deepseek-harness`, {
      method: 'POST', headers: {authorization: `Bearer ${token}`, 'content-type': 'application/json'},
      body: JSON.stringify(payload), signal: AbortSignal.timeout(2000), redirect: 'error'
    });
  } catch { /* fail open; never log private messages or token */ }
}
