// Shared frame for the worlds that bring their own shader. A world supplies GLSL for:
//   vec3 skyAt(vec3 r)                                     the background in a direction
//   vec3 colourOf(float m,vec3 p,vec3 n,float par,inout float glow)   the plain colour of a material; set glow for things that shine
//   vec3 lightOn(vec3 c,vec3 p,vec3 n,vec3 rd,float t,float l,float lit)   how light falls on it
//   vec3 airOver(vec3 c,vec3 p,vec3 rd,float t,float glow)     fog, haze or dust in between
// Materials shared by all models are answered by plainColour; a world only handles its own.
const paintedShader=({world,edge=.6,edgeColour='uPal[1]',sketch='mix(PAPER,uPal[1],.12)',gain='1.',gel='.72'})=>`
vec3 plainColour(float m,vec3 p,vec3 n,float par,inout float glow){
 if(m==40.){glow=1.;return mix(SUNCOL,vec3(1.),.35);}
 if(m==16.||m==33.){glow=1.;return mix(SUNCOL,vec3(1.,.97,.88),clamp(par,0.,1.)*.6);}
 if(m==31.){glow=1.;return mix(SEAMID,vec3(1.),.12+.4*uKick);}if(m==32.){glow=1.;return mix(LEAF,vec3(1.),.10+.4*clamp(par,0.,1.));}
 if(m==18.){glow=1.;return mix(SUNCOL,vec3(1.),uSnare);}if(m==21.){glow=1.;return mix(GLOW,SUNCOL,clamp(par,0.,1.));}if(m==13.){glow=.6;return LEAF;}
 if(m==5.)return mix(ROCK,uPal[1],.4);if(m==6.||m==37.)return LEAF;if(m==8.||m==4.||m==7.)return vec3(.93,.91,.86);if(m==9.)return mix(uPal[1],SEA,.3);
 if(m==10.||m==25.)return mix(SUNCOL,GLOW,.4);if(m==12.)return mix(GLOW,ROCK,.55);if(m==14.)return mix(SEA,ROCK,.3);if(m==17.)return mix(SEAMID,SEA,.35+.4*step(.55,noise(vec2(par*230.,atan(n.x,n.y)*4.))));
 if(m==20.)return mix(LAND,LEAF,.4);if(m==22.||m==23.)return vec3(.88,.83,.72);if(m==24.)return mix(SUNCOL,vec3(.9,.65,.25),.5);if(m==34.)return mix(ROCK,vec3(.35),.5)*.7;if(m==36.)return vec3(.75,.73,.70);
 if(m==39.){glow=1.;return vec3(0.);}if(m==41.){glow=1.;return mix(SUNCOL,GLOW,step(.4,noise(p.xy*.10+uTime*.4)));}return mix(ROCK,uPal[1],.2);}
${world}
void main(){vec2 f=gl_FragCoord.xy;ivec2 i=ivec2(f);vec4 P=posAt(i),N=norAt(i);float m=floor(N.w);vec3 rd=normalize(uView*vec3((2.*f-uRes)/uRes.y,uFocal)),col;float t=max(distance(P.xyz,uCam),.1);
 if(m<.5){col=mix(PAPER,skyAt(rd),mix(.12,1.,stampMask(B_SKY,f)));}
 else{vec3 p=P.xyz,n=N.xyz;if(dot(n,rd)>0.&&m!=1.)n=-n;int w=int(max(1.,floor(uRes.y/800.)));bool dust=particle(N.w);float e=dust?0.:inkEdge(i,P,N,t,w),glow=0.;
  float lit=t>150.||m==2.?1.:litAt(p,n),l=dot(n,LIGHT);vec3 c=colourOf(m,p,n,P.w,glow);if(m>=31.&&m<=33.)c*=${gel}+(1.-${gel})*1.6*pow(1.-abs(dot(n,rd)),1.4);col=glow>.5?c:mix(lightOn(c,p,n,rd,t,l,lit),c,glow);
  col=mix(col,${edgeColour},e*${edge.toFixed(2)}*(1.-glow)*smoothstep(260.,30.,t));
  int b=m==1.?B_LAND:m==2.?B_SEA:B_GATE;col=mix(mix(${sketch},uPal[1],e*.8),col,mix(.10,1.,stampMask(b,f)));
  col=airOver(col,p,rd,t,glow);col*=1.-.22*uTension*(1.-glow);}
 outColor=vec4(col*(${gain}),0.);}`;
