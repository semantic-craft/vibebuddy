// Read-only DSH V4 observer. Runs in Desktop's bundled Node, without booting DSH
// or loading its configuration/credentials. stdout is a private pipe to Sonori.
const fs=require('node:fs'),path=require('node:path'),z=require('node:zlib');
const LIMIT=16*1024*1024, TEXT_LIMIT=256*1024;
function bytes(fd,at,n,size){if(at+n>size)return null;const b=Buffer.alloc(n);return fs.readSync(fd,b,0,n,at)===n?b:null;}
// Zstandard framing only: skip compressed block bodies, never decode historical
// prompts. RFC 8878 frame descriptor + block headers; dictionaries are refused.
function frameEnd(fd,at,size){
 const h=bytes(fd,at,5,size);if(!h)return null;
 if(h.readUInt32LE(0)!==0xfd2fb528)throw Error('invalid-frame');
 const d=h[4];if(d&0x18 || d&3)throw Error('unsupported-frame');
 const single=!!(d&32),flag=d>>6;
 let p=at+5+(single?0:1)+([single?1:0,2,4,8][flag]);
 while(true){const b=bytes(fd,p,3,size);if(!b)return null;const v=b.readUIntLE(0,3),kind=(v>>1)&3;if(kind===3)throw Error('invalid-block');p+=3+(kind===1?1:v>>>3);if(p>size)return null;if(v&1)break;}
 p+=(d&4)?4:0;return p<=size?p:null;
}
function decodeFrame(fd,at,end,size){if(end-at>LIMIT)throw Error('frame-too-large');return z.zstdDecompressSync(bytes(fd,at,end-at,size),{maxOutputLength:LIMIT}).toString('utf8');}
class Monitor {
 constructor(root,emit){this.root=fs.realpathSync(root);this.emit=emit;this.since=Date.now();this.files=new Map();this.active=new Map();this.highWater=new Map();this.pending=new Set();this.closed=false;}
 paths(dir=this.root,depth=0){if(depth>3)return [];let entries;try{entries=fs.readdirSync(dir,{withFileTypes:true});}catch(e){if(e.code==='ENOENT')return [];throw e;}const result=[];for(const e of entries){if(e.isSymbolicLink())continue;const p=path.join(dir,e.name);if(e.isDirectory())result.push(...this.paths(p,depth+1));else if(/^session\.v\d+\.jsonl(?:\.zstd)?$/.test(e.name))result.push(p);}return result;}
 baseline(){for(const p of this.paths()){const s=fs.lstatSync(p);this.remember(p,s,s.size);} }
 remember(p,s,baseline){if(this.files.size>=8192&&!this.files.has(p))throw Error('too-many-sessions');const state={ino:s.ino,baseline,offset:0,size:s.size,header:null};this.files.set(p,state);return state;}
 read(p){
 if(this.closed)return;
 try{p=fs.realpathSync(p);}catch(e){if(e.code==='ENOENT')return;throw e;}
 const relative=path.relative(this.root,p);if(relative.startsWith('..')||path.isAbsolute(relative))return;
 let s;try{s=fs.lstatSync(p);}catch(e){if(e.code==='ENOENT')return;throw e;}
 if(!s.isFile()||s.isSymbolicLink()||!/^session\.v4\.jsonl(?:\.zstd)?$/.test(path.basename(p)))return;
 // Refuse symlinked ancestors as well as the file itself.
 if(fs.realpathSync(p)!==path.resolve(p))return;
 let st=this.files.get(p);
 if(!st)st=this.remember(p,s,0);
 else if(st.ino!==s.ino||s.size<st.size){if(st.header)this.active.delete(st.header.id);st=this.remember(p,s,s.size);}
 if(st.size===s.size&&st.offset>=s.size)return;
 st.size=s.size;
 const fd=fs.openSync(p,'r');try{
  if(p.endsWith('.zstd')){
   while(st.offset<s.size){const at=st.offset,end=frameEnd(fd,at,s.size);if(end===null)break;
    // Header is the first frame. Only frames crossing the baseline are decoded.
    if(at===0||end>st.baseline)this.lines(decodeFrame(fd,at,end,s.size),st,end>st.baseline);
    st.offset=end;
   }
  }else{
   // Raw JSONL is uncommon; stream bounded chunks and advance only complete lines.
   while(st.offset<s.size){const b=bytes(fd,st.offset,Math.min(LIMIT,s.size-st.offset),s.size);const last=b.lastIndexOf(10);if(last<0){if(b.length===LIMIT)throw Error('line-too-large');break;}
    const end=st.offset+last+1;this.lines(b.subarray(0,last+1).toString('utf8'),st,end>st.baseline);st.offset=end;
   }
  }
 }finally{fs.closeSync(fd);}
 }
 lines(text,st,live){for(const line of text.split('\n')){if(!line.trim())continue;const e=JSON.parse(line);
  if(e.type==='session'){if(e.version!==4||typeof e.id!=='string')throw Error('unsupported-version');st.header=e;st.inherited=!!e.isSeeded;continue;}
  if(e.type==='session/end-seed'){st.inherited=false;continue;}
  const h=st.header;if(st.inherited||!h||h.origin==='subagent'||(h.delegationDepth??0)>0||!live)continue;
  // Timestamps protect against copied/migrated files and a frame crossing startup.
  if(!Number.isFinite(e.time)||e.time<this.since)continue;
  const d=e.data;if(!d||!Number.isSafeInteger(d.turn))continue;
  if(e.type==='turn/start'){
   if(d.turn<=(this.highWater.get(h.id)??-1)||this.active.get(h.id)?.turn===d.turn)continue;
   if(this.active.size>=32)this.active.delete(this.active.keys().next().value);
   this.active.set(h.id,{turn:d.turn,text:''});
   this.emit({kind:'start',hook_event_name:'UserPromptSubmit',session_id:h.id,completion_id:`turn:${d.turn}`,timestamp:new Date(e.time).toISOString(),cwd:h.cwd});
  }
  const a=this.active.get(h.id);if(!a||a.turn!==d.turn)continue;
  if(e.type==='assistant/message'){
   const text=(d.message?.content??[]).filter(b=>b.type==='text'&&typeof b.text==='string').map(b=>b.text).join('\n');
   a.text=d.interrupted||Buffer.byteLength(text)>TEXT_LIMIT?'':text;
  }
  if(e.type==='turn/end'){
   this.active.delete(h.id);this.highWater.set(h.id,d.turn);
   if(this.highWater.size>8192)throw Error('too-many-sessions');
   if(d.reason?.kind==='completed'&&a.text.trim())this.emit({kind:'completion',hook_event_name:'Stop',session_id:h.id,completion_id:`turn:${d.turn}`,last_assistant_message:a.text,timestamp:new Date(e.time).toISOString(),cwd:h.cwd});
  }
 }}
 start(){
 // Watch first, baseline second: queued changes cannot race the initial snapshot.
 this.watcher=fs.watch(this.root,{recursive:true},(_event,name)=>{
  if(name){const p=path.join(this.root,name.toString());if(/session\.v\d+\.jsonl(?:\.zstd)?$/.test(p))this.pending.add(p);else this.discover=true;}else this.discover=true;
  if(!this.timer)this.timer=setTimeout(()=>this.flush(),150);
 });
 this.watcher.on('error',()=>{this.emit({kind:'status',value:'监听中断，请重新启用 DeepSeek Harness'});this.close();});
 this.baseline();this.emit({kind:'status',value:'正在只读监听，等待新任务完成'});
 }
 flush(){this.timer=null;if(this.closed)return;try{if(this.discover){for(const p of this.paths())if(!this.files.has(p))this.pending.add(p);this.discover=false;}for(const p of this.pending){try{this.read(p);}catch{this.emit({kind:'status',value:'会话格式或读取失败，未播报该回合'});}}}finally{this.pending.clear();}}
 close(){this.closed=true;this.watcher?.close();clearTimeout(this.timer);this.active.clear();}
}
module.exports={Monitor,frameEnd,decodeFrame};
if(require.main===module){
 const root=process.argv[2];if(!root)process.exit(2);
 const m=new Monitor(root,x=>{if(!process.stdout.write(JSON.stringify(x)+'\n')){m.close();process.exitCode=1;}});
 try{m.start();}catch{process.stdout.write(JSON.stringify({kind:'status',value:'无法监听 DSH 会话目录，请先运行 Desktop'})+'\n');process.exitCode=1;}
 // Parent-owned stdin closes on normal exit and SIGKILL, leaving no orphan helper.
 process.stdin.resume();process.stdin.on('end',()=>{m.close();});
 process.on('SIGTERM',()=>{m.close();process.exit();});process.stdout.on('error',()=>{m.close();process.exit();});
}
