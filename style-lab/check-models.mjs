// Usage: node check-models.mjs
// Builds every model and reports bad numbers and surfaces without normals (those draw as blank white).
import {spawn} from 'node:child_process';import {readFileSync,mkdtempSync,writeFileSync,rmSync} from 'node:fs';import {dirname} from 'node:path';import {fileURLToPath} from 'node:url';
const here=dirname(fileURLToPath(import.meta.url)),o={};
// A copy of the page whose builder keeps the vertices for inspection.
const copy=here+'/.check-models.html',source=readFileSync(here+'/world.html','utf8'),done='done(){return upload(';if(!source.includes(done))throw Error('the builder has changed');writeFileSync(copy,source.replace(/done\(\)\{return (upload\(.*?\));\}/,'done(){const mesh=$1;(globalThis.vertsOf??=new Map()).set(mesh,this.v);return mesh;}'));
const profile=mkdtempSync('/tmp/vizprobe-');
const c=spawn('chromium',['--headless=new','--user-data-dir='+profile,'--use-angle=gl','--enable-gpu','--ignore-gpu-blocklist','--allow-file-access-from-files','--window-size=960,627','--mute-audio','--remote-debugging-port=0',`file://${here}/.check-models.html`]);
const quit=k=>{rmSync(copy,{force:true});c.once('exit',()=>{try{rmSync(profile,{recursive:true,force:true,maxRetries:5,retryDelay:100})}catch{}process.exit(k)});c.kill('SIGKILL');};setTimeout(()=>{console.log('timed out');quit(1)},55000);
const port=await new Promise(r=>{let s='';c.stderr.on('data',d=>{s+=d;const m=s.match(/ws:\/\/127\.0\.0\.1:(\d+)/);if(m)r(m[1])})});await new Promise(r=>setTimeout(r,700));
const page=(await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==='page'),ws=new WebSocket(page.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
const ev=x=>new Promise(r=>{ws.onmessage=e=>r(JSON.parse(e.data).result);ws.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression:x,awaitPromise:true,returnByValue:true}}))}).then(r=>r.exceptionDetails?'ERROR '+(r.exceptionDetails.exception?.description??r.exceptionDetails.text):r.result?.value);
for(let i=0;i<120&&!(await ev("typeof ready==='object'||!!document.getElementById('err')?.textContent"));i++)await new Promise(r=>setTimeout(r,150));
const state=await ev(`$('err').textContent?'ERROR '+$('err').textContent:typeof ready==='undefined'?'ERROR script did not finish':ready.then(()=>{manual=true;scale=1.2;setTheme(${(o.theme??1)-1});palette=${(o.palette??1)-1};return song?'ok':'ERROR no song: '+$('start').textContent})`);
if(state!=='ok'){console.log(String(state).slice(0,1500));quit(1);}
console.log(await ev(`(()=>{const out=[];let n=0;for(const name of Object.keys(meshes)){const world='',v=vertsOf.get(meshes[name]);if(!v){out.push(name+': not made by the builder');continue}n++;const by={};let nan=0;for(let i=0;i<v.length;i+=7){if(!v.slice(i,i+7).every(Number.isFinite))nan++;const k=by[v[i+6]]??=[0,0];k[0]++;if(Math.hypot(v[i+3],v[i+4],v[i+5])<.5)k[1]++;}if(nan)out.push(world+' '+name+': '+nan+' bad numbers');for(const[m,[a,z]]of Object.entries(by))if(z/a>.2)out.push(world+' '+name+': material '+m+' has no normal on '+Math.round(100*z/a)+'%');}return n+' models built\\n'+out.join('\\n')})()`));
quit(0);
