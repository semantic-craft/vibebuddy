// Run with installed Harness Electron Node and its app.asar/dsh/package.json path.
const {createRequire}=require('module');
const assert=require('assert/strict');
(async()=>{
 const r=createRequire(process.argv[2]);
 const {Context,Service}=await import(r.resolve('@deepseek-ai/cordis'));
 const plugin=await import(require('url').pathToFileURL(require('path').join(__dirname,'../Sources/SonoriApp/Resources/dsh-sonori/index.js')).href);
 const ctx=new Context(); let mounted=false;
 const fiber=ctx.plugin({...plugin,apply(c){mounted=true;return plugin.apply(c)}});
 class Sessions extends Service{constructor(c){super(c,'sessions')}}
 ctx.plugin(Sessions);
 await new Promise(r=>setTimeout(r,100));
 assert(mounted,'installed Cordis must mount the plugin');
 await fiber.dispose();
 console.log('Installed DeepSeek Harness 0.2.0-rc.2 Cordis injection + disposal passed');
})().catch(e=>{console.error(e);process.exitCode=1});
