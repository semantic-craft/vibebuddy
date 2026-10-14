// Native V2 event shapes captured from OpenCode 2.0.28; isolated HTTP sink.
import assert from 'node:assert/strict';
import {mkdtempSync, readFileSync, writeFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
const root = mkdtempSync(join(tmpdir(), 'sonori-v2-'));
try {
  process.env.SONORI_HOOK_TOKEN_FILE = join(root, 'token');
  writeFileSync(process.env.SONORI_HOOK_TOKEN_FILE, 'fixture-'.repeat(8), {mode:0o600});
  const source = readFileSync(new URL('./hooks/sonori-v2.js', import.meta.url), 'utf8').replace('import { Plugin } from "@opencode/plugin";', 'const Plugin = {define: value => value};');
  const {default: plugin} = await import('data:text/javascript;base64,'+Buffer.from(source).toString('base64'));
  const sent=[]; globalThis.fetch=async (_,options)=>{sent.push(JSON.parse(options.body));return new Response('{}');};
  function events(id, {text='Synthetic final',finish='stop',end='session.execution.succeeded',directory=root}={}) {
    return [
      ['session.inbox.enqueued',{item:{type:'user',payload:{text:'Synthetic requirement'}}}],
      ['session.step.started',{assistantMessageID:'message-'+id}],
      ['session.text.ended',{assistantMessageID:'message-'+id,text}],
      ['session.step.ended',{assistantMessageID:'message-'+id,finish}],
      [end,{}], [end,{}]
    ].map(([type,data])=>({type,data:{sessionID:id,...data},location:{directory},created:1791944277122}));
  }
  const stream=[...events('good'),...events('tool',{finish:'tool-calls'}),...events('cancel',{end:'session.execution.interrupted'}),...events('oversize',{text:'x'.repeat(262145)}),...events('foreign',{directory:'/other'}),...events('empty',{text:''})];
  let finished;const complete=new Promise(r=>finished=r);
  const cleanup=plugin.setup({location:{directory:root},event:{subscribe:async function*(){for(const event of stream)yield event;finished();}}});
  await complete;await cleanup();
  assert.equal(sent.length,1); assert.equal(sent[0].session_id,'good');assert.equal(sent[0].completion_id,'message-good');assert.equal(sent[0].requirement_context,'Synthetic requirement');
  console.log('V2: completion, duplicate, tool-only, cancellation, size, location and empty-body checks passed.');
} finally {rmSync(root,{recursive:true,force:true});}
