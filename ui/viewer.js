// Orthographic camera in millimeters. All geometry comes from the Rust importer.
const vertex = `
attribute vec3 point;
attribute vec3 normal;
uniform vec3 right,up,eye;
uniform vec2 scale;
uniform float center;
varying vec3 n,pos;
void main(){
  pos=point; n=normal;
  vec3 p=point-vec3(0.,0.,center);
  gl_Position=vec4(vec2(dot(p,right),dot(p,up))*scale,-dot(p,eye)/1500.,1.);
}`;
const fragment = `
precision highp float;
varying vec3 n,pos;
uniform float floorPass,radius,gridWidth,center;
uniform vec3 eye;
float grid(float spacing){
 vec2 d=abs(fract(pos.xy/spacing+.5)-.5)*spacing;
 return 1.-smoothstep(0.,gridWidth,min(d.x,d.y));
}
void main(){
 if(floorPass>0.5){
   float r=length(pos.xy)/radius;
   float shadow=1.-smoothstep(.56,1.22,r);
   float gridline=grid(10.)*.14+grid(50.)*.17;
   vec3 bed=vec3(.185,.232,.29)+gridline*vec3(.48,.56,.63);
   bed*=1.-.49*shadow;
   gl_FragColor=vec4(bed,1.);
 } else {
   vec3 N=normalize(n);
   if(dot(N,eye)<0.) N=-N;
   vec3 L=normalize(vec3(-.45,-.55,.88));
   float key=max(0.,dot(N,L));
   float fill=max(0.,dot(N,normalize(vec3(.9,.15,.4))));
   float rim=pow(1.-max(0.,dot(N,eye)),3.);
   float gloss=pow(max(dot(N,normalize(L+eye)),0.),18.);
   vec3 color=vec3(.64,.188,.056)+key*vec3(.45,.302,.14)+fill*vec3(.24,.155,.075);
   color+=gloss*vec3(.18,.18,.12)+rim*vec3(.07,.071,.052);
   color*=.79+.21*smoothstep(0.,center*.92,pos.z);
   gl_FragColor=vec4(color,1.);
 }
}`;
const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
export class Viewer{
 constructor(canvas){
  this.el=canvas;this.iso();
  this.gl=canvas.getContext('webgl',{alpha:true,antialias:true});
  if(this.gl)this.init();
  else this.ctx=canvas.getContext('2d');
  new ResizeObserver(()=>this.draw()).observe(canvas);
  canvas.onpointerdown=e=>{canvas.setPointerCapture(e.pointerId);this.drag=[e.clientX,e.clientY]};
  canvas.onpointermove=e=>{
   if(!this.drag)return;
   this.yaw-=(e.clientX-this.drag[0])*.009;
   this.pitch=Math.min(Math.PI/2,Math.max(.04,this.pitch+(e.clientY-this.drag[1])*.009));
   this.drag=[e.clientX,e.clientY];this.draw();
  };
  canvas.onlostpointercapture=()=>this.drag=null;
  canvas.onwheel=e=>{e.preventDefault();this.zoom(Math.exp(-Math.sign(e.deltaY)*.12))};
 }
 init(){
  const gl=this.gl,p=this.program=gl.createProgram();
  for(const [type,text] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]){
   const shader=gl.createShader(type);
   gl.shaderSource(shader,text);gl.compileShader(shader);
   if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
   gl.attachShader(p,shader);
  }
  gl.linkProgram(p);gl.useProgram(p);gl.enable(gl.DEPTH_TEST);
  if(!gl.getProgramParameter(p,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(p));
  this.uniform=name=>gl.getUniformLocation(p,name);
  this.buffer=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,this.buffer);
  for(const [name,offset] of [['point',0],['normal',12]]){
   const loc=gl.getAttribLocation(p,name);gl.enableVertexAttribArray(loc);
   gl.vertexAttribPointer(loc,3,gl.FLOAT,false,24,offset);
  }
 }
 iso(){this.yaw=.53;this.pitch=.54;this.draw()}
 top(){this.yaw=0;this.pitch=Math.PI/2;this.draw()}
 zoom(x){this.magnification=Math.max(.15,Math.min(12,(this.magnification||1)*x));this.draw()}
 fit(){this.magnification=1;this.draw()}
 set(buffer,bed){
  const raw=new DataView(buffer),count=raw.getUint32(80,true);
  const a=bed/2,vertices=new Float32Array(36+18*count);
  let k=0;
  for(const [x,y] of [[-a,-a],[a,-a],[a,a],[-a,-a],[a,a],[-a,a]]){
   vertices.set([x,y,-.01,0,0,1],k);k+=6;
  }
  let mx=0,my=0,h=0;
  for(let i=0;i<count;i++){
   const f=j=>raw.getFloat32(84+50*i+j*4,true);
   for(let j=3;j<12;j+=3){
    const x=f(j)-a,y=f(j+1)-a,z=f(j+2);
    vertices.set([x,y,z,f(0),f(1),f(2)],k);k+=6;
    mx=Math.max(mx,Math.abs(x));my=Math.max(my,Math.abs(y));h=Math.max(h,z);
   }
  }
  this.data=vertices;this.size=[2*mx,2*my,h];this.radius=Math.max(mx,my);
  this.diagonal=Math.hypot(...this.size);
  if(this.gl)this.gl.bufferData(this.gl.ARRAY_BUFFER,vertices,this.gl.STATIC_DRAW);
  this.fit();return {count,size:this.size};
 }
 draw(){
  const el=this.el;
  if(!this.data||!el.clientWidth)return;
  const dpr=Math.min(2,devicePixelRatio);
  const w=el.width=Math.round(el.clientWidth*dpr),h=el.height=Math.round(el.clientHeight*dpr);
  const pixels=Math.min(w*.86,h*.76)/this.diagonal*this.magnification;
  const c=Math.cos(this.yaw),s=Math.sin(this.yaw),v=Math.sin(this.pitch),u=Math.cos(this.pitch);
  const right=[c,s,0],up=[-s*v,c*v,u],eye=[s*u,-c*u,v],center=this.size[2]/2;
  const gl=this.gl;
  if(!gl){
   const g=this.ctx,faces=[];
   // Software fallback for environments without WebGL.
   for(let i=36;i<this.data.length;i+=18){
    const tri=[];let d=0;
    for(let j=i;j<i+18;j+=6){
     const p=[this.data[j],this.data[j+1],this.data[j+2]-center];
     tri.push([w/2+pixels*dot(p,right),h/2-pixels*dot(p,up)]);d+=dot(p,eye);
    }
    const n=this.data.subarray(i+3,i+6);
    faces.push({tri,d,shade:45+18*dot(n,[-.4,-.45,.8])});
   }
   faces.sort((a,b)=>a.d-b.d);
   for(const {tri,shade} of faces){
    g.fillStyle=g.strokeStyle='hsl(19,90%,'+shade+'%)';
    g.beginPath();g.moveTo(...tri[0]);g.lineTo(...tri[1]);g.lineTo(...tri[2]);g.closePath();g.fill();g.stroke();
   }
   return;
  }
  gl.viewport(0,0,w,h);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
  const at=this.uniform;
  gl.uniform3fv(at('right'),right);gl.uniform3fv(at('up'),up);gl.uniform3fv(at('eye'),eye);
  gl.uniform2f(at('scale'),2*pixels/w,2*pixels/h);
  gl.uniform1f(at('center'),center);gl.uniform1f(at('radius'),this.radius);
  gl.uniform1f(at('gridWidth'),1.3*dpr/pixels);
  gl.uniform1f(at('floorPass'),1);gl.drawArrays(gl.TRIANGLES,0,6);
  gl.uniform1f(at('floorPass'),0);gl.drawArrays(gl.TRIANGLES,6,this.data.length/6-6);
 }
}

export function plot(el,layer){
 const dpr=Math.min(2,devicePixelRatio);
 const w=el.width=Math.round(el.clientWidth*dpr),h=el.height=Math.round(el.clientHeight*dpr);
 const g=el.getContext('2d'),lines=layer.paths;
 let x0=Infinity,x1=-Infinity,y0=Infinity,y1=-Infinity;
 for(const [x,y,a,b] of lines){x0=Math.min(x0,x,a);x1=Math.max(x1,x,a);y0=Math.min(y0,y,b);y1=Math.max(y1,y,b)}
 if(!lines.length){g.fillStyle='white';g.fillText('No extrusion on this layer',w/2-60,h/2);return}
 const top=(el.clientWidth<610?142:95)*dpr,bottom=109*dpr;
 const zoom=Math.min(w*.81/Math.max(1,x1-x0),Math.max(60,h-top-bottom)/Math.max(1,y1-y0));
 g.translate(w/2,(h+top-bottom)/2);g.scale(zoom,-zoom);g.translate(-(x0+x1)/2,-(y0+y1)/2);
 g.lineWidth=Math.max(.36,1.1*dpr/zoom);g.lineCap='round';
 for(const k of [3,4,2,1]){
  g.strokeStyle=['','#ff804c','#58d2cc','#e6c26a','#bb9afe'][k];
  g.beginPath();
  for(const [x,y,a,b,kind] of lines)if(kind===k){g.moveTo(x,y);g.lineTo(a,b)}
  g.stroke();
 }
}
