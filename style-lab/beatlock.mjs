// Checks that swaying follows the beat when the listener's reports are late, jittery and the tempo changes.
import{readFileSync}from'fs';import vm from'vm';
let clock=0;const ctx={performance:{now:()=>clock*1000},document:{hidden:false},console,Math,clamp01:x=>Math.max(0,Math.min(1,x)),PACE:{surpriseGap:2},CUE_RATE:20,Float32Array,Float64Array};
vm.createContext(ctx);const src=readFileSync(new URL('live.js',import.meta.url),'utf8');vm.runInContext(src+';this.api={ears,startLiveSong,takeHeard,advanceLive}',ctx);
const{ears,startLiveSong,takeHeard,advanceLive}=ctx.api,song=startLiveSong(),plan={steps:1e12};let phase=2.3,worst=0,jump=0,prev=0;
for(let i=0;i<60*60;i++){const dt=1/60;clock+=dt;const bpm=clock<30?174:128;phase+=dt*bpm/60;
 if(i%2===0){const p=((phase%4)+4)%4;takeHeard({music:true,sure:clock>2,bpm,beatPhase:p%1,beatInBar:(Math.floor(p)+(clock>12&&clock<14?1:0))%4,bands:[0,0,0,0,0],hits:[]});}
 advanceLive(plan,dt);const e=song.beats-phase,off=Math.abs(e-Math.round(e));if(clock>16&&!(clock>30&&clock<48))worst=Math.max(worst,off*60/bpm*1000);if(i)jump=Math.max(jump,(song.beats-prev)/(dt*bpm/60));prev=song.beats;}
const bar=((Math.round(song.beats-phase)%4)+4)%4;console.log(`bar ${bar?'off by '+bar:'aligned'}, largest offset from the beat ${worst.toFixed(1)} ms, fastest step ${jump.toFixed(2)}x normal speed`);
