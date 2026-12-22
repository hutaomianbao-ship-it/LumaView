// Draw the original lake wallpaper and app mark. Pre-rendered files live in assets.
// Optional: npm install --no-save @napi-rs/canvas && node scripts/art.cjs
const {createCanvas}=require('@napi-rs/canvas'), fs=require('fs');
let seed=20261219;
function rand(){seed=(1664525*seed+1013904223)>>>0;return seed/4294967296}
const curve=(a,b,t)=>a+(b-a)*t;
function grad(c,x,y,X,Y,colors){
 const g=c.createLinearGradient(x,y,X,Y);for(const [k,v] of colors)g.addColorStop(k,v);return g
}
function line(c,x,y,r,s,col,w=1){
 c.strokeStyle=col;c.lineWidth=w;c.beginPath();c.moveTo(x,y);c.lineTo(r,s);c.stroke()
}
function sky(mode='lake'){
 seed=20261219;
 const unit=mode==='lake'?2:1,day=mode==='day'
 const b=createCanvas(1280*unit,720*unit),c=b.getContext('2d');c.scale(unit,unit)
 c.fillStyle=grad(c,0,0,0,720,[[0,'#0b111c'],[.36,'#152a3c'],[.56,'#285366'],[.71,'#669696'],[.775,'#adc4ab'],[1,'#0e1a23']])
 if(day)c.fillStyle=grad(c,0,0,0,720,[[0,'#d9efff'],[.21,'#96ceef'],[.48,'#b7e3ec'],[.67,'#ffdfa4'],[.79,'#ffeacd'],[1,'#9ccdd2']])
 c.fillRect(0,0,1280,720)
 function glow(x,y,w,h,col){c.save();c.translate(x,y);c.scale(w,h);
 const g=c.createRadialGradient(0,0,0,0,0,1);g.addColorStop(0,col);g.addColorStop(1,col.slice(0,7)+'00')
 c.fillStyle=g;c.fillRect(-1,-1,2,2);c.restore()}
 if(day){
   glow(221,204,550,390,'#e7fffe6e')
   glow(972,454,510,365,'#fff5cdb5')
   for(let [x,y,w] of [[120,246,255],[280,314,165],[710,342,128],[1165,185,235]]){
     glow(x,y,w,22,'#ffffff50')
     glow(x-w*.33,y-7,w*.4,18,'#ffffff59')
     glow(x+w*.3,y+2,w*.55,9,'#ffffff63')
     glow(x-w*.7,y+22,w*.32,3,'#ffffff88')
   }
 }else {
 glow(608,264,410,270,'#06101d73')
 glow(174,427,648,340,'#3db5ae44')
 glow(978,516,422,251,'#ffb08f83')
 glow(978,500,196,164,'#ffac777a')
 for(let i=0;i<290;i++){
   let x=rand()*1280,y=rand()*430,r=.24+rand()**5*1.02
   if(Math.abs(x-640)<213&&y>140)continue
   c.globalAlpha=.15+rand()*.65
   c.fillStyle='#e2fff9';c.beginPath();c.arc(x,y,r,0,Math.PI*2);c.fill();
   if(r>1.1){glow(x,y,6,6,'#b6fafba6');line(c,x-3,y,x+3,y,'#b0f4f7',.45);line(c,x,y-3,x,y+3,'#b0f4f7',.45)}
 }
 }
 c.globalAlpha=1
 const horizon=552, sx=976,sy=477
 glow(sx,sy,110,110,'#ffd69488')
 c.fillStyle=grad(c,0,sy-36,0,sy+36,[[0,'#fff6cf'],[1,'#ffbe93']])
 if(day)c.fillStyle='#fffdef'
 c.beginPath();c.arc(sx,sy,36,0,Math.PI*2);c.fill()
 for(let i=0;i<26;i++){
   let x=rand()*1290,y=rand()*94+411
   glow(x,y,rand()*225+30,rand()*7+1,'#fff5d823')
 }
 // Fractal ridges recede into the evening mist.
 function profile(points,amp){
   const arr=[];
   function edge(x,y,X,Y,a){
     if(Math.abs(X-x)<1.6){arr.push([x,y]);return}
     const mx=(x+X)/2,my=(y+Y)/2+(rand()-.5)*a
     edge(x,y,mx,my,a*.62);edge(mx,my,X,Y,a*.62)
   }
   for(let i=1;i<points.length;i++)edge(...points[i-1],...points[i],amp)
   return arr.concat([points.at(-1)])
 }
 function ridge(points,amp,top,bottom,base=555,trees=0){
   if(day){
     const depth=Math.min(1,Math.max(0,(base-550)/125))
     const tint=(c,amount)=>{
       const n=parseInt(c.slice(1),16)
       return 'rgb('+[155,206,209].map((v,i)=>Math.round(curve(n>>(16-8*i)&255,v,amount))).join(',')+')'
     }
     top=tint(top,.52-depth*.36); bottom=tint(bottom,.53-depth*.31);
   }
   const p=profile(points,amp)
   const peak=Math.min(...p.map(k=>k[1]));
   c.fillStyle=grad(c,0,peak,0,base,[[0,top],[1,bottom]]);
   c.beginPath();c.moveTo(p[0][0],base);for(const a of p)c.lineTo(...a);c.lineTo(p.at(-1)[0],base);c.closePath();c.fill();
   if(!trees)return
   for(let [x,y] of p)if(rand()>.48)pine(x,y+3,3+rand()**1.4*trees*Math.min(1,(base-y)/50),c.fillStyle)
 }
 function pine(x,y,h,color){
  const w=h*(.085+rand()*.12)
  c.fillStyle=color;c.beginPath();c.moveTo(x,y-h)
  let a=[];for(let i=1;i<=17;i++){
   let Y=y-h+i*h/17,l=(i%2?.95:.48)*i*w/17
   c.lineTo(x+l*(rand()*.6+.7),Y);a.push([x-l*(rand()*.6+.7),Y])
  }
  for(let p of a.reverse())c.lineTo(...p)
  c.fill()
 }
 ridge([[0,359],[64,399],[154,379],[296,457],[441,425],[573,501],[681,469],[820,512],[895,482],[980,520],[1140,444],[1280,470]],30,'#386272','#96b6af')
 ridge([[0,424],[105,437],[220,407],[422,501],[535,480],[687,529],[784,515],[871,540],[1030,504],[1080,481],[1280,423]],24,'#265161','#71a09f')
 ridge([[0,349],[76,380],[205,465],[314,446],[414,505],[583,534],[698,552]],23,'#193a4d','#477980',554,6)
 ridge([[739,554],[850,531],[973,541],[1100,485],[1210,459],[1280,420]],18,'#1b394d','#43747c',554,6)
 glow(sx,540,293,71,'#ffdaa381')
 c.fillStyle=grad(c,0,horizon,0,720,[[0,'#6f9fa0'],[.16,'#386978'],[.68,'#142f42'],[1,'#091421']]);c.fillRect(0,horizon,1280,190)
 c.save();c.beginPath();c.rect(0,horizon,1280,200);c.clip()
 glow(sx,552,229,116,'#f7c38d99')
 for(let i=0;i<1700;i++){
   let x=rand()*1280, d=rand()**1.7*164,y=horizon+d
   line(c,x,y,x+rand()*65,y,i%2?'#94d9cc11':'#001e3615',rand()*1.2+.3)
 }
 for(let i=0;i<170;i++){
   let d=rand()**1.6*113, w=rand()*32+3, x=sx+(rand()-.5)*(108+d*.75)-w*.5
   c.globalAlpha=rand()*.85*(1-d/135)
   line(c,x,horizon+d,x+w,horizon+d,'#ffdc9e',rand()*1.65+.2)
 }
 c.globalAlpha=1;c.restore()
 ridge([[0,374],[125,467],[237,502],[361,556],[587,568]],21,'#102537','#214454',568,16)
 ridge([[1280,471],[1172,489],[1127,525],[1008,572],[851,581]],16,'#132939','#1c4050',581,15)
 ridge([[0,457],[128,528],[263,565],[384,591],[482,596]],14,'#0b1d2d','#112b3a',596,26)
 ridge([[1280,481],[1122,561],[1008,618],[875,627]],17,'#0a1928','#112736',627,27)
 ridge([[0,540],[124,576],[190,634],[330,656],[429,689],[621,720]],26,'#091725','#0a1420',723,48)
 ridge([[1280,540],[1163,603],[1090,643],[962,666],[798,720]],22,'#081522','#091421',723,45)
 for(let i=0;i<36;i++){let x=rand()*204;pine(x,658,rand()*145*(1-x/235)+42,'#081420')}
 for(let i=0;i<23;i++){let x=rand()*160;pine(1280-x,665,rand()*153*(1-x/160)+47,'#071321')}
 for(let [x,y,s] of [[830,439,1],[849,430,.72],[809,425,.55],[873,434,.48],[861,421,.5]]){
   c.strokeStyle='#183344';c.beginPath();c.moveTo(x-8*s,y-3*s);c.quadraticCurveTo(x-3*s,y-3*s,x,y);c.quadraticCurveTo(x+2*s,y-4*s,x+8*s,y-5*s);c.lineWidth=s*1.35;c.stroke()
 }
 c.fillStyle=grad(c,0,590,0,720,[[0,'#08121e00'],[1,'#08111df5']]);c.fillRect(0,590,1280,130)
 let img=c.getImageData(0,0,b.width,b.height),p=img.data
 for(let i=0;i<p.length;i+=4){let d=(rand()+rand()-1)*6;p[i]+=d;p[i+1]+=d;p[i+2]+=d}
 c.putImageData(img,0,0)
 fs.writeFileSync('assets/'+mode+'.jpg',b.toBuffer('image/jpeg',mode==='lake'?94:90))
}
function logo(n){
 const b=createCanvas(n,n),c=b.getContext('2d');c.scale(n/256,n/256)
 c.beginPath();c.roundRect(4,4,248,248,66)
 c.fillStyle=grad(c,40,0,216,256,[[0,'#b1ffe5'],[.53,'#56e5c3'],[1,'#28acd2']]);c.fill();
 c.fillStyle='#0d2333';c.beginPath();c.moveTo(56,185);c.lineTo(110,79);c.quadraticCurveTo(115,68,126,74);c.lineTo(204,122);c.quadraticCurveTo(216,129,204,137);c.lineTo(126,185);c.closePath();c.fill()
 c.fillStyle='#75eed0';c.beginPath();c.moveTo(112,186);c.lineTo(145,124);c.lineTo(173,157);c.lineTo(137,190);c.fill()
 c.fillStyle='#0e3043';c.beginPath();c.arc(71,77,16,0,Math.PI*2);c.fill()
 return b.toBuffer('image/png')
}
sky('day')
sky('night')
if(process.argv.includes('--home-only')) process.exit(0)
sky()
const sizes=[16,24,32,48,64,128,256],pngs=sizes.map(logo),header=Buffer.alloc(6+16*sizes.length)
header.writeUInt16LE(1,2);header.writeUInt16LE(sizes.length,4)
let offset=header.length
pngs.forEach((p,i)=>{const o=6+16*i;header[o]=header[o+1]=sizes[i]%256;header.writeUInt16LE(1,o+4);header.writeUInt16LE(32,o+6);header.writeUInt32LE(p.length,o+8);header.writeUInt32LE(offset,o+12);offset+=p.length})
fs.writeFileSync('assets/luma.ico',Buffer.concat([header,...pngs]))
fs.writeFileSync('assets/mark.png',pngs.at(-1))

