// Prints the sections the live page would see, for the listener's reports (.jsonl) or for an audio file analysed in the page.
import{readFileSync}from'fs';import vm from'vm';
const src=readFileSync(new URL('world.html',import.meta.url),'utf8'),from=src.indexOf('function makeFollower('),end=src.indexOf('// Eases the look of the world');
const ctx={CUE_RATE:20,clamp01:x=>Math.max(0,Math.min(1,x))};vm.createContext(ctx);vm.runInContext(src.slice(from,end)+';this.make=makeFollower',ctx);
let L;const file=process.argv[2]??'/tmp/heard.jsonl';
if(file.endsWith('.jsonl'))L=readFileSync(file,'utf8').trim().split('\n').map(JSON.parse);
else{const{createRequire}=await import('module'),{execFileSync}=await import('child_process'),{analyseSong}=createRequire(import.meta.url)('./analyse.js'),b=execFileSync('ffmpeg',['-v','error','-i',file,'-f','f32le','-ac','2','-ar','44100','-'],{maxBuffer:1<<30}),p=new Float32Array(b.buffer.slice(b.byteOffset,b.byteOffset+b.length)),n=p.length>>1,l=new Float32Array(n),r=new Float32Array(n),m=new Float32Array(n);for(let i=0;i<n;i++){l[i]=p[2*i];r[i]=p[2*i+1];m[i]=(l[i]+r[i])/2;}
 const A=analyseSong(m,44100,l,r),v=A.live,known=i=>Math.min(1,1.35*A.buildTension[Math.max(0,Math.round((i/20-A.bar)*A.fps))]);L=Array.from({length:v.full.length*5},(_,i)=>{const j=Math.floor(i/5);return{sub:v.sub[j],full:v.full[j],build:v.build[j],buildTension:known(j),preDrop:v.preDrop[j]};});}
const song={bar:240/172},out=[];let lifts=[],last=-1;
const f=ctx.make(song,()=>{},(b,t)=>{if(!b)lifts.push(t.toFixed(1))},{landBy:20,redBy:180,longestGap:2,allOnDrop:true});
for(let i=0;i<L.length/5;i++){const h=L[i*5];if(h.sure)song.bar=240/h.bpm;const s=f.step(i/20,h);if(s!==last){out.push(`${(i/20).toFixed(1)} ${['intro','calm','build','DROP'][s]}`);last=s;}}
console.log(out.join(' | '));console.log('colours lift at',lifts.join(' '));
