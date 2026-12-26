// Usage: node shoot-world.mjs OUT [t=SECONDS,...] [events=name,...|all] [at=START] [after=SECONDS] [palette=N] [theme=1-4]
// Renders a contact sheet: either moments of the song as directed, or single events forced at a given time.
import {spawn} from 'node:child_process';import {mkdtempSync,writeFileSync,rmSync} from 'node:fs';import {dirname} from 'node:path';import {fileURLToPath} from 'node:url';
const here=dirname(fileURLToPath(import.meta.url)),[out,...rest]=process.argv.slice(2),o=Object.fromEntries(rest.map(a=>a.split('=')));
const profile=mkdtempSync('/tmp/vizprobe-');
const c=spawn('chromium',['--headless=new','--user-data-dir='+profile,'--use-angle=gl','--enable-gpu','--ignore-gpu-blocklist','--allow-file-access-from-files','--window-size=960,627','--mute-audio','--remote-debugging-port=0',`file://${here}/world.html`]);
const quit=k=>{c.once('exit',()=>{try{rmSync(profile,{recursive:true,force:true,maxRetries:5,retryDelay:100})}catch{}process.exit(k)});c.kill();};setTimeout(()=>{console.log('timed out');quit(1)},55000);
const port=await new Promise(r=>{let s='';c.stderr.on('data',d=>{s+=d;const m=s.match(/ws:\/\/127\.0\.0\.1:(\d+)/);if(m)r(m[1])})});await new Promise(r=>setTimeout(r,700));
const page=(await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==='page'),ws=new WebSocket(page.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
const ev=x=>new Promise(r=>{ws.onmessage=e=>r(JSON.parse(e.data).result);ws.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression:x,awaitPromise:true,returnByValue:true}}))}).then(r=>r.exceptionDetails?'ERROR '+(r.exceptionDetails.exception?.description??r.exceptionDetails.text):r.result?.value);
for(let i=0;i<120&&!(await ev("typeof ready==='object'||!!document.getElementById('err')?.textContent"));i++)await new Promise(r=>setTimeout(r,150));
const state=await ev(`$('err').textContent?'ERROR '+$('err').textContent:typeof ready==='undefined'?'ERROR script did not finish':ready.then(()=>{manual=true;scale=1.2;setTheme(${(o.theme??1)-1});palette=${(o.palette??1)-1};return song?'ok':'ERROR no song: '+$('start').textContent})`);
if(state!=='ok'){console.log(String(state).slice(0,1500));quit(1);}
const result=await ev(`(()=>{const events='${o.events??''}',names=events==='all'?Object.keys(SCENES):events.split(',').filter(Boolean),jobs=names.length?names.map(n=>({n,t:null})):[${o.t??''}].map(t=>({t}));
 const cols=3,w=640,h=360,sheet=document.createElement('canvas');sheet.width=cols*w;sheet.height=Math.ceil(jobs.length/cols)*h;const g=sheet.getContext('2d');g.font='bold 20px sans-serif';const log=[];
 jobs.forEach((j,i)=>{try{let t=j.t;if(j.n){const kind=SCENES[j.n].kind,start=${o.at??0}||(kind==='calm'?60:kind==='build'?96:113);const from=j.n==='tsunami'||kind==='build'?start:start;forced=[{name:j.n,from,to:from+8*song.bar,length:8*song.bar,forced:true}];replan();t=from+${o.after??4.6};}
  render(t);const label=(j.n?j.n:t+'s '+plans[mode].scenes.filter(s=>s.from<=t&&t<s.to).map(s=>s.name));const x=i%cols*w,y=Math.floor(i/cols)*h;g.drawImage(canvas,x,y,w,h);g.fillStyle='#000b';g.fillRect(x,y,g.measureText(label).width+16,28);g.fillStyle='#fff';g.fillText(label,x+8,y+21);const e=gl.getError();if(e)log.push(label+' glError '+e);}catch(x){log.push((j.n??j.t)+': '+x.stack.slice(0,300));}});
 window.log=log.join('\\n');return sheet.toDataURL('image/jpeg',.88)})()`);
if(!result.startsWith('data:')){console.log(result.slice(0,1500));quit(1);}
writeFileSync(`${here}/shots/${out}.jpg`,Buffer.from(result.split(',')[1],'base64'));console.log((await ev('window.log'))||'no errors');quit(0);
