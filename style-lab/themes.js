// The worlds. Each brings its palettes, events, landmarks and small objects; the song reactions, pacing and camera are shared.
// Palettes: paper ink skyTop glow land rock sea seaMid sun leaf. City and space use the same slots for neon and poster colours.
const THEMES=[
 {name:'Japan',palettes:PALETTES,scenes:JAPAN,land:JAPAN_LAND,opening:['paperCranes','moon','foxMasks','umbrellas'],ambient:drawGround,tree:'tree',gate:'torii',boat:'boat',landmark:'pagoda',flyer:'crane',debris:'boulder'},
 {name:'Greek myth',scenes:GREEK,land:GREEK_LAND,opening:['icarus','statues','pegasus','fleet'],ambient:greekAmbient,tree:'cypress',gate:'greekGate',boat:'trireme',landmark:'temple',flyer:'crane',debris:'boulder',palettes:[
  {name:'Aegean',weather:0,pal:hex('f3ecdc 2b1f18 3d86b4 f6d79a b7ab78 9a8f80 1c5f8c 4aa6bd e0a126 66803f')},
  {name:'Black figure',weather:0,pal:hex('eba86a 1a0f0a b9572b f6d3a0 4b2a1b 2b1812 21130f 74381f f8ead0 331d14')},
  {name:'Red figure',weather:0,pal:hex('150d0b f3c79a 2a1511 d97a44 8f4526 5b2a1b 0d0908 4a2116 e98a4e b65a30')},
  {name:'Wrath of Zeus',weather:2,pal:hex('d9d5ca 14131c 2a2b48 cda54e 74716b 45434f 1a2642 4d6386 f0c040 58633f')}]},
 {name:'Cyberpunk city',scenes:CITY,land:CITY_LAND,towers:true,glow:true,opening:['holoKoi','traffic','droneShow','vinyl'],ambient:cityAmbient,tree:'cityTower',gate:'neonArch',boat:'hoverBoat',landmark:'billboard',flyer:'drone',debris:'car',palettes:[
  {name:'Sector 9 rain',weather:2,pal:hex('05070a 6fd3e6 0c2028 c46a34 14171a 262c30 070c10 e83a55 ffb46e 3f86ad')},
  {name:'Toxic smog',weather:0,pal:hex('060805 a6e6b8 14241c 8f9a48 14170f 282d24 080d09 e8552c ffe0a2 4f9f7c')},
  {name:'Red district',weather:2,pal:hex('080506 ff9a6a 1c0a12 a83a34 181113 30232a 0c0609 f02c48 ffc08e 8a4a86')},
  {name:'Cold chrome',weather:1,pal:hex('05080c a8dcf2 10202f 6f93ab 161b20 2c353d 0a1118 ff4b58 fff0d6 5a8ed0')}]},
 {name:'Deep space',scenes:SPACE,land:SPACE_LAND,dry:true,glow:true,opening:['planets','jellies','asteroids','astronauts'],ambient:spaceAmbient,tree:'alienTree',gate:'stargate',boat:'satellite',landmark:'dome',flyer:'fighter',debris:'boulder',palettes:[
  {name:'Pulp cover',weather:1,pal:hex('15122c 0b0a1a 43306f f0874a cf6040 82384f 221a42 2f94a0 ffd27c 3fc4a6')},
  {name:'Ice moon',weather:1,pal:hex('0b1626 060c16 1f4468 9fd8e0 8fb7c4 4b7490 12263f 3f7fb0 fff0c4 f08a7a')},
  {name:'Toxic',weather:1,pal:hex('0e1a1a 060d0d 1f4a40 d8e05a 7a9a3e 3f5f3a 10282c 2f9a7a fff0a0 e0559a')},
  {name:'Red giant',weather:1,pal:hex('1e0c14 100609 5a1c2e ff7a3c b8422e 6e2433 2a0f1e a8436a ffe09a f2b84a')}]},
 ABYSS_WORLD,
 DESERT_WORLD,
 BODY_WORLD,
 DREAM_WORLD,
 NORSE_WORLD,
 JUNGLE_WORLD,
 CARNIVAL_WORLD,
 ARCADE_WORLD,
 SOUND_WORLD,
 DINO_WORLD,
 CLOCKWORK_WORLD,
 POPUP_WORLD,
 COMPUTER_WORLD,
];
let theme=0,THEME=THEMES[0];buildWhenIdle();
