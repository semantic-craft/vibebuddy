// Offline contract fixture: no OpenCode server, real home or HTTP request.
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const directory = mkdtempSync(join(tmpdir(), 'sonori-plugin-'));
try {
  process.env.SONORI_HOOK_TOKEN_FILE = join(directory, 'token');
  writeFileSync(process.env.SONORI_HOOK_TOKEN_FILE, 'fixture-token-'.repeat(5), { mode: 0o600 });
  const { Sonori } = await import('data:text/javascript;base64,' + Buffer.from(readFileSync(new URL('./hooks/sonori.js', import.meta.url))).toString('base64'));
  const delivered = [];
  globalThis.fetch = async (url, options) => { delivered.push({url, body: JSON.parse(options.body)}); return new Response('{}'); };
  let calls = 0;
  const plugin = await Sonori({ directory, client: { session: { messages: async options => {
    calls++; assert.equal(options.query.limit, 20); assert.ok(options.signal instanceof AbortSignal);
    return { data: [
      { info: { role: 'user' }, parts: [{type: 'text', text: 'Synthetic requirement'}] },
      { info: { id: 'final-1', role: 'assistant', time: {completed: 1791936000000} }, parts: [{type: 'text', text: 'Synthetic final'}, {type: 'tool', text: 'not spoken'}] }
    ] };
  } } } });
  await plugin.event({event: {type: 'message.updated'}});
  assert.equal(calls, 0);
  await plugin.event({event: {type: 'session.idle', properties: {sessionID: 'fixture'}}});
  assert.equal(delivered.length, 1);
  assert.equal(delivered[0].body.completion_id, 'final-1');
  assert.equal(delivered[0].body.last_assistant_message, 'Synthetic final');
  assert.equal(delivered[0].body.requirement_context, 'Synthetic requirement');
  assert.match(delivered[0].url, /^http:\/\/127\.0\.0\.1:9876\/hook\?agent=opencode$/);
  console.log('OpenCode plugin offline contract passed.');
} finally { rmSync(directory, { recursive: true, force: true }); }
