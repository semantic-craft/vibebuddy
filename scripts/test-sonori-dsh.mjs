import {apply, inject} from '../Sources/SonoriApp/Resources/dsh-sonori/index.js';
import assert from 'node:assert/strict';
import {mkdtempSync, writeFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
const dir = mkdtempSync(`${tmpdir()}/sonori-dsh-test-`), events = new Map(), sent = [];
assert.deepEqual(inject, ['sessions'], 'runtime service dependency must mount');
const previousFetch = globalThis.fetch;
try {
  process.env.SONORI_HOOK_TOKEN_FILE = `${dir}/token`; writeFileSync(`${dir}/token`, 'x'.repeat(64));
  globalThis.fetch = async (url, options) => { sent.push({url, body: JSON.parse(options.body)}); return {ok:true}; };
  apply({on(name, fn) { events.set(name, fn); }});
  const session = {id:'fixture', header:{}};
  const emit = (type, data, subject=session) => events.get('session/event')(subject, {type, data, time:1792000000000});
  const turn = (n, reason='completed', text='最终正文') => {
    emit('turn/start', {turn:n});
    emit('assistant/message', {turn:n, message:{content:[{type:'reasoning', text:'不朗读思考'}, {type:'text',text}]}});
    emit('turn/end', {turn:n,reason:{kind:reason}});
  };
  turn(1); await new Promise(resolve=>setImmediate(resolve));
  // Two points per turn: the start as the prompt is taken, the result at the end, same completion_id.
  assert.equal(sent.length, 2); assert.equal(sent[0].body.hook_event_name, 'UserPromptSubmit'); assert.equal(sent[0].body.completion_id, 'turn:1');
  assert.equal(sent[0].body.last_assistant_message, undefined); assert.equal(sent[1].body.hook_event_name, 'Stop'); assert.equal(sent[1].body.last_assistant_message, '最终正文');
  const stops = () => sent.filter(s => s.body.hook_event_name === 'Stop');
  emit('turn/end', {turn:1,reason:{kind:'completed'}}); turn(2,'interrupted'); turn(3,'error'); turn(4,'completed','');
  turn(5,'completed','x'.repeat(256*1024+1));
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(stops().length, 1, 'interrupted, failed, empty and oversized turns send no result');
  assert.equal(sent.length, 6, 'but every top-level turn start is announced');
  turn(6); await new Promise(resolve=>setImmediate(resolve));
  assert.equal(stops().length, 2); assert.notEqual(stops()[0].body.completion_id, stops()[1].body.completion_id);
  emit('turn/start',{turn:7},{id:'child',header:{origin:'subagent'}});
  emit('assistant/message',{turn:7,message:{content:[{type:'text',text:'child'}]}},{id:'child',header:{origin:'subagent'}});
  emit('turn/end',{turn:7,reason:{kind:'completed'}},{id:'child',header:{origin:'subagent'}});
  assert.equal(sent.length, 8, 'subagent turns send neither point');
  const beforeBurst = sent.length;
  globalThis.fetch = async (url, options) => { await new Promise(r=>setTimeout(r,20)); sent.push({body:JSON.parse(options.body)}); };
  for (let n=10; n<18; n++) turn(n);
  await events.get('dispose')();
  assert.equal(sent.length-beforeBurst, 16, 'concurrent starts and completions must queue');
  globalThis.fetch = async () => { throw Error('offline'); }; turn(8);
  await events.get('dispose')();
  console.log('DeepSeek plugin: start, completion, retry, cancellation, reasoning, oversized text, child isolation and offline checks passed');
} finally { globalThis.fetch = previousFetch; delete process.env.SONORI_HOOK_TOKEN_FILE; rmSync(dir,{recursive:true,force:true}); }
