// Original scalable artwork for the empty state. The application embeds its PNG.
const {createCanvas,Path2D}=require('@napi-rs/canvas'),fs=require('fs');
const S=3,W=456,H=226,buf=createCanvas(W*S,H*S),c=buf.getContext('2d');
c.scale(S,S);
let seed=7;
const random=()=>((seed=(1664525*seed+1013904223)>>>0)/4294967296);
const mix=(a,b,t)=>a+(b-a)*t;
function gradient(top,bottom,...colors){
 const g=c.createLinearGradient(0,top,0,bottom);
 colors.forEach((k,i)=>g.addColorStop(i/(colors.length-1),k));return g;
}
function box(x,y,w,h,col,r=0){
 c.fillStyle=col;c.beginPath();c.roundRect(x,y,w,h,r);c.fill();
}
function circle(x,y,r,col){c.fillStyle=col;c.beginPath();c.arc(x,y,r,0,Math.PI*2);c.fill()}
function poly(col,...p){
 c.fillStyle=col;c.beginPath();p.forEach(([x,y])=>c.lineTo(x,y));c.closePath();c.fill()
}
function haze(x,y,w,h,col){
 c.save();c.translate(x,y);c.scale(w,h);const g=c.createRadialGradient(0,0,0,0,0,1);
 g.addColorStop(0,col);g.addColorStop(1,col.substring(0,7)+'00');box(-1,-1,2,2,g);c.restore()
}
function ridge(col,amp,base,...points){
 let pts=[];
 function edge(x,y,u,v,k){
   if(u-x<.6){pts.push([x,y]);return}
   const j=(x+u)/2,l=(y+v)/2+(random()-.5)*k;
   edge(x,y,j,l,k*.6);edge(j,l,u,v,k*.6)
 }
 for(let i=1;i<points.length;i++)edge(...points[i-1],...points[i],amp)
 poly(col,[points[0][0],base],...pts,points.at(-1),[points.at(-1)[0],base])
}
function pine(x,y,h,col){
 const w=h*.14;let pts=[[x,y-h]];
 for(let i=1;i<7;i++)pts.push([x+w*i/6,y-h+i*h/6],[x+w*.35*i/6,y-h+i*h/6-.5]);
 let left=pts.map(([X,Y])=>[x+x-X,Y]).reverse();poly(col,...pts,...left)
}
function dunes(){
 box(0,0,200,148,gradient(0,148,'#854373','#f37863','#ffd091','#ff9156'));
 haze(42,62,55,66,'#ffc357aa');circle(43,54,14,'#fff3be')
 for(let i=0;i<26;i++)haze(random()*130,48+random()*28,24,1.5,'#fff4c446')
 ridge('#de6a50',4,120,[0,78],[33,67],[68,83],[101,78],[206,80]);
 for(let i=0;i<4;i++){
   let y=i*16+82;
   c.beginPath();c.moveTo(-3,y);
   c.bezierCurveTo(25,y-9*i,56,y+20,104,y-1);c.lineTo(210,y-27);c.lineTo(210,160);c.lineTo(-3,160);c.closePath()
   c.fillStyle=gradient(y-10,y+22,['#ffbd79','#fb8e50','#dc6135','#a73938'][i],['#eb6542','#ba3442','#902243','#53162f'][i]);c.fill()
 }
 for(let x of [19,28,36]){
   let y=26+random()*8;c.strokeStyle='#5c2842';c.lineWidth=1;c.beginPath();c.moveTo(x-3,y-1);c.lineTo(x,y);c.lineTo(x+2,y-2);c.stroke()
 }
}
function night(){
 box(0,0,200,148,gradient(0,126,'#1b184e','#5848b0','#d68fe2','#ffb3a7'));
 haze(132,70,64,42,'#fd9afd66');
 for(let i=0;i<172;i++){let x=random()*184,y=random()*88;circle(x,y,random()*.42,'#fffef8c0')}
 for(let i=0;i<3;i++){
   const top=[95,112,133][i];
   ridge(gradient(top-12,149,['#624187','#34286a','#1f1849'][i],'#291e4b'),6,160,[0,top],[74,top-15],[115,top],[141,top-6],[167,top-24],[200,top-11])
 }
 let x=142,y=43;
 haze(x,y,24,24,'#ffffff35');circle(x,y,9,'#fff6e2');
 for(let i=0;i<7;i++)haze(x-6+random()*25,y+6+random()*7,16,1,'#fecffa92');
}
function alpine(){
 box(0,0,230,158,gradient(0,106,'#036c91','#29beda','#9feadb','#fff1cd'));
 haze(55,61,77,70,'#fff5ae98')
 circle(54,52,16,'#fff8da')
 for(let i=0;i<20;i++)haze(random()*216,random()*25+39,24,1+random()*2,'#fffde483')
 ridge('#88cfd1',5,126,[0,73],[53,58],[74,71],[128,57],[177,62],[230,38]);
 ridge(gradient(50,111,'#4097b6','#8ed0cb'),5,119,[0,77],[44,70],[84,84],[173,57],[192,68],[230,55])
 const p=[[19,99],[55,78],[76,72],[88,57],[97,59],[115,41],[120,42],[133,27],[139,33],[145,36],[161,58],[168,54],[192,76],[221,89]]
 ridge(gradient(27,101,'#166289','#5593aa','#86caca'),3,113,...p)
 ridge(gradient(27,98,'#fffef0','#bde8ef'),2,100,...p); // snow face
 poly('#4396ad',[20,102],[73,77],[84,72],[88,58],[90,72],[98,65],[100,70],[111,58],[107,69],[122,54],[133,28],[141,44],[146,44],[152,57],[156,56],[164,69],[169,56],[179,72],[215,97])
 poly('#18597e',[133,28],[140,36],[145,37],[163,62],[170,56],[192,78],[205,83],[213,97],[146,97],[156,85],[138,66],[143,68],[135,47],[132,51])
 poly('#63b6c9',[116,41],[114,50],[105,59],[106,53],[87,78],[89,74],[105,53])
 poly('#fffede',[155,58],[160,65],[168,54],[165,65],[163,63],[151,71])
 poly('#a7e0e1',[137,43],[140,50],[151,56],[141,43],[145,51])
 ridge(gradient(64,113,'#27788b','#2c9396'),5,117,[0,68],[70,91],[121,100],[164,76],[189,82],[230,57])
 haze(90,101,114,12,'#b3f1d484')
 box(0,100,224,50,gradient(100,150,'#b6f6d6','#40c5c0','#148389','#104054'));
 for(let i=0;i<430;i++){
   let x=random()*208,y=random()**2*42+100;
   box(x,y,random()*14,.25,i%2?'#0a797454':'#faf6c838')
 }
 for(let i=0;i<49;i++){let x=random()*32+36,y=random()*26+100;box(x,y,random()*12,.35,'#fffbb5bb')}
 ridge(gradient(65,112,'#145667','#126976'),3,107,[0,64],[21,86],[58,97],[102,107]);
 ridge(gradient(59,104,'#14506e','#146678'),4,105,[119,105],[144,99],[178,87],[216,58]);
 ridge('#073f50',2,113,[140,113],[180,100],[217,79]);
 for(let i=0;i<145;i++){let x=random()*68;pine(x,107-x*.16,random()*x*.15,'#0b5662');pine(219-x,109,random()*(67-x)*.44,'#073f50')}
 ridge('#082f41',3,168,[0,114],[27,135],[58,140],[78,147],[118,157],[157,142],[206,123],[225,123]);
 for(let i=0;i<90;i++){
    let x=random()*50;pine(x,137,(51-x)*(.43+random()*.79),'#082f41');pine(224-x,146,(50-x)*(.5+random()*.87),'#082f41')
 }
 for(let i=0;i<8;i++){let x=random()*19;pine(x,141,24+random()*62,'#062835');pine(219-x,147,34+random()*47,'#062835')}
 // tiny sailboat at rest
 box(94,117,10,1,'#092e45');poly('#fffbe0',[99,105],[99,116],[93,116]);poly('#ff9c48',[100,107],[100,116],[104,116]);
 for(let i=0;i<7;i++)box(96+random()*3,120+i,random()*4,.4,'#ffffbc8c')
}
function print(x,y,w,h,t,r,draw){
 c.save();c.translate(x,y);c.rotate(t*Math.PI/180);c.translate(-w/2,-h/2);
 c.save();c.shadowColor='#00000077';c.shadowBlur=16*S;c.shadowOffsetY=7*S;box(0,0,w,h,'#334359',r);c.restore();
 c.save();c.beginPath();c.roundRect(0,0,w,h,r);c.clip();draw();c.restore()
 c.beginPath();c.roundRect(.6,.6,w-1.2,h-1.2,r-.6);c.lineWidth=1.25;c.strokeStyle='#ffffff87';c.stroke()
 c.restore()
}
print(131,117,182,128,-13,14,dunes)
print(325,117,182,128,13,14,night)
print(228,109,216,148,0,15,alpine)
fs.writeFileSync('assets/gallery.png',buf.toBuffer('image/png'))
// A pair of 32, 48 and 64 pixel grab cursors, with a consistent central hot spot.
function pointer(closed,n){
 const tile=createCanvas(n,n),k=tile.getContext('2d');k.scale(n/32,n/32);
 let path=new Path2D(closed?'M8 19 Q5 16 6 14 Q7 12 9 14 L9 11 Q9 8 12 10 Q14 7 16 10 Q19 7 20 11 Q24 10 24 13 L24 18 Q24 21 21 24 L12 24 Q12 22 8 19 Z M12 10 L12 13 M16 10 L16 13 M20 11 L20 14':'M7 19 Q3 15 5 14 Q6 13 10 16 L7 9 C6 6 9 5 10 8 L13 13 L12 6 C12 3 15 3 15.5 6 L16 12 L17.5 6 C18 3 21 4 21 7 L20 13 L22 9 C23 6 26 8 25 10 L24 15 Q24 21 21 24 L12 24 Q11 22 7 19 Z');
 k.lineJoin=k.lineCap='round';k.strokeStyle='#101114';k.lineWidth=1.35;k.fillStyle='#ffffff';k.fill(path);k.stroke(path);const src=k.getImageData(0,0,n,n).data,row=Math.ceil(n/32)*4;
 const dib=Buffer.alloc(40+n*n*4+row*n);
 dib.writeUInt32LE(40);dib.writeInt32LE(n,4);dib.writeInt32LE(n*2,8);
 dib.writeUInt16LE(1,12);dib.writeUInt16LE(32,14);dib.writeUInt32LE(n*n*4+row*n,20);
 for(let y=0;y<n;y++)for(let x=0;x<n;x++){
    let i=((n-1-y)*n+x)*4,d=40+4*(y*n+x);
    dib[d]=src[i+2];dib[d+1]=src[i+1];dib[d+2]=src[i];dib[d+3]=src[i+3];
    if(!src[i+3])dib[40+n*n*4+y*row+Math.floor(x/8)]|=128>>(x%8);
 }
 return dib
}
for(let [name,hand] of [['grab',false],['grabbing',true]]){
 const sizes=[32,48,64],header=Buffer.alloc(54);header.writeUInt16LE(2,2);header.writeUInt16LE(3,4);let offset=54;
 const imgs=sizes.map((s,i)=>{let p=pointer(hand,s),o=i*16+6;header[o]=header[o+1]=s;header.writeUInt16LE(s/2,o+4);header.writeUInt16LE(s/2,o+6);header.writeUInt32LE(p.length,o+8);header.writeUInt32LE(offset,o+12);offset+=p.length;return p});
 fs.writeFileSync('assets/'+name+'.cur',Buffer.concat([header,...imgs]))
}
