// Usage: node shoot-song.mjs [live] [paletteNumber=N] SECONDS...  Renders stills of the song test to shots/ from one browser.
import {spawn} from 'node:child_process';import {mkdtempSync,writeFileSync} from 'node:fs';import {dirname} from 'node:path';import {fileURLToPath} from 'node:url';
const here=dirname(fileURLToPath(import.meta.url)),args=process.argv.slice(2),live=args.includes('live'),pal=+(args.find(a=>a.startsWith('paletteNumber='))?.split('=')[1]??1)-1,times=args.filter(a=>!isNaN(a));
const c=spawn('chromium',['--headless=new','--user-data-dir='+mkdtempSync('/tmp/vizprobe-'),'--use-angle=gl','--enable-gpu','--ignore-gpu-blocklist','--allow-file-access-from-files','--window-size=1280,807','--mute-audio','--remote-debugging-port=0',`file://${here}/song.html`]);
const quit=k=>{c.kill();process.exit(k)};setTimeout(()=>{console.log('timed out');quit(1)},55000);
const port=await new Promise(r=>{let s='';c.stderr.on('data',d=>{s+=d;const m=s.match(/ws:\/\/127\.0\.0\.1:(\d+)/);if(m)r(m[1])})});await new Promise(r=>setTimeout(r,1500));
const page=(await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x=>x.type==='page'),ws=new WebSocket(page.webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
const ev=x=>new Promise(r=>{ws.onmessage=e=>r(JSON.parse(e.data).result);ws.send(JSON.stringify({id:1,method:'Runtime.evaluate',params:{expression:x,awaitPromise:true,returnByValue:true}}))}).then(r=>r.exceptionDetails?'ERROR '+(r.exceptionDetails.exception?.description??r.exceptionDetails.text):r.result?.value);
const state=await ev(`$('err').textContent?'ERROR '+$('err').textContent:ready.then(()=>{manual=true;scale=1;mode=${live?1:0};palette=${pal};return song?'ok':'no song: '+$('start').textContent})`);
if(state!=='ok'){console.log(state);quit(1);}
for(const t of times){const d=await ev(`render(${t});canvas.toDataURL('image/png')`);if(!d.startsWith('data:')){console.log(t,d.slice(0,900));continue;}writeFileSync(`${here}/shots/song${live?'-live':''}_${t}.png`,Buffer.from(d.split(',')[1],'base64'));}
quit(0);
