import importlib.util, pathlib, json, hashlib, time, os, subprocess, signal
repo=pathlib.Path(__file__).resolve().parents[3]
import tempfile
root=pathlib.Path(tempfile.mkdtemp(prefix='sonori-closeout-ui-'))
template=json.loads((repo/'Tests/SonoriCoreTests/Fixtures/inbox-v4-137.json').read_text())
snapshot=template['snapshot'];agent=snapshot['agents'][0]['id'];base=snapshot['reports'][0]
reports=[];bodies=[];now=time.time()-978307200
for n in range(2001):
 native='closeout-'+str(n);parts=[agent['source'],agent['accountScope'],agent['stableAgentID'],native]
 identifier=''.join(str(len(x.encode()))+':'+x for x in parts)
 r=dict(base,id=identifier,nativeID=native,receivedAt=now-n,occurredAt=now-n,isRead=n<2000,playback='played',speakerName='隔离测试')
 reports.append(r);bodies.append({'id':identifier,'text':'仅用于隔离验收的合成回报 '+str(n)})
snapshot.update(reports=reports,queue=[],connections=[],agents=snapshot['agents'][:1],paused=True,automatic=False,sourceReportAliases={})
body=json.dumps(bodies,ensure_ascii=False,separators=(',',':')).encode();name='inbox-v1.json.bodies-'+hashlib.sha256(body).hexdigest()+'.json'
(root/name).write_bytes(body);(root/'inbox-v1.json').write_text(json.dumps({'version':4,'bodies':name,'snapshot':snapshot},ensure_ascii=False))
spec=importlib.util.spec_from_file_location('lifecycle',repo/'scripts/app-lifecycle.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
with m.qa_bundle(repo/'dist/Sonori.app') as (target,lease,directory):
 env={k:os.environ[k] for k in ('PATH','HOME','TMPDIR','LANG') if k in os.environ}
 child=subprocess.Popen([str(target/'Contents/MacOS/Sonori'),'--ui-smoke-test','--lineup-preview','--data-directory',str(root)],env=env,pass_fds=(lease.fileno(),))
 print(json.dumps({'pid':child.pid,'app':str(target),'fixture':str(root)}),flush=True)
 signal.signal(signal.SIGTERM,lambda *_:child.terminate())
 signal.signal(signal.SIGINT,lambda *_:child.terminate())
 try: code=child.wait()
 finally:
  if child.poll() is None: child.terminate();child.wait()
 print('app_exit='+str(code),flush=True)
