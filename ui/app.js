import {Viewer,plot} from './viewer.js';
const $=id=>document.getElementById(id);
const token=location.hash.slice(1)||sessionStorage.getItem('session');
if(token)sessionStorage.setItem('session',token);
history.replaceState(null,'','/');
const viewer=new Viewer($('scene'));
let data,filename,mesh,job,currentLayer,layerSeq=0,busy=false,turn=[0,0,0],height=.2,walls=2;
const native=()=>$('printer').value==='Klipper';
const bed=()=>native()?220:$('printer').value==='A1 mini'?180:256;
const settings=()=>({printer:$('printer').value,material:$('material').value,height,walls,
 infill:+$('infill').value,scale:+$('scale').value,turn,supports:$('supports').checked});
function message(text=''){$('error').textContent=text;$('error').hidden=!text}
async function request(path,body,params={}){
 const r=await fetch('/'+path,{method:'POST',body,headers:{'X-Session':token,'X-Settings':JSON.stringify(settings()),...params}});
 if(!r.ok)throw Error(await r.text());
 return r;
}
async function run(label,fn){
 if(busy)return;
 busy=true;message();$('toast').textContent=label;$('toast').hidden=false;
 for(const id of ['settings','tools','slice','import','defaults','export','project','guide','prepare','preview'])$(id).inert=true;
 try{await fn()}catch(e){message(e.message)}
 finally{busy=false;$('toast').hidden=true;
 for(const id of ['settings','tools','slice','import','defaults','export','project','guide','prepare','preview'])$(id).inert=false}
}
function showPreview(on){
 for(const id of ['scene','tools','camera','hints'])$(id).hidden=on;
 for(const id of ['paths','legend','scrub'])$(id).hidden=!on;
 $('prepare').classList.toggle('chosen',!on);$('preview').classList.toggle('chosen',on);
 if(on)refreshLayer();else viewer.draw();
}
function invalidate(){
 job=null;currentLayer=null;layerSeq++;$('result').hidden=true;$('preview').disabled=true;
 $('slice').innerHTML='Slice plate <span>→</span>';showPreview(false);message();
}
function profile(){
 if(native()){$('material').value='PLA';$('supports').checked=false}
 $('material').disabled=native();$('supports').disabled=native();
 $('volume').textContent=[bed(),bed(),Math.min(bed(),250)].join(' × ')+' mm  ·  0.4 mm nozzle';
 $('profile').textContent=native()?'Experimental Klipper output. Use simple, self-supporting solids. Requires START_PRINT and END_PRINT macros.':'Uses your local Bambu Studio profiles. Textured PEI plate, single filament.';
 $('plate').textContent=native()?'PLATE 01   /   RUST':'PLATE 01   /   BAMBU STUDIO';
}
async function load(buf,name){
 invalidate();profile();
 $('slice').disabled=true;$('project').disabled=true;$('export').disabled=true;
 const prepared=await (await request('model',buf)).arrayBuffer();
 const info=viewer.set(prepared,bed());mesh=prepared;data=buf;filename=name;
 $('name').textContent=name;$('details').textContent=info.size.map(x=>x.toFixed(1)).join(' × ')+' mm';
 $('triangles').textContent=info.count.toLocaleString()+' triangles';
 $('project').disabled=false;$('export').disabled=false;
 const [x,y,z]=info.size;
 if(Math.max(x,y)>bed()-10+.0001||z>Math.min(250,bed())+.0001)message('Too large for this bed. Reduce scale or rotate the part.');
 else $('slice').disabled=false;
}
function clearTransform(){turn=[0,0,0];$('scale').value=100;viewer.iso()}
function reload(){return run('Preparing model…',()=>load(data,filename))}
function sample(){run('Loading sample…',async()=>{clearTransform();await load(await (await request('sample')).arrayBuffer(),'Twist.stl')})}
function importModel(file){
 if(!file)return;
 if(!/\.(stl|3mf)$/i.test(file.name)||file.size>32*1024*1024)return message('Choose an STL or 3MF up to 32 MiB.');
 run('Reading geometry…',async()=>{
  const old=settings();clearTransform();
  try{await load(await file.arrayBuffer(),file.name)}
  catch(err){turn=old.turn;$('scale').value=old.scale;if(data)await load(data,filename);throw err}
 });
}
$('file').onchange=e=>{importModel(e.target.files[0]);e.target.value=''};
$('import').onclick=()=>$('file').click();
window.ondragover=e=>{e.preventDefault();if(!busy)$('overlay').hidden=false};
window.ondragleave=e=>{if(!e.relatedTarget)$('overlay').hidden=true};
window.ondrop=e=>{e.preventDefault();$('overlay').hidden=true;importModel(e.dataTransfer.files[0])};
$('printer').onchange=reload;
$('scale').onchange=()=>{$('scale').value=Math.max(1,Math.min(1000,+$('scale').value||100));reload()};
$('reset').onclick=()=>{clearTransform();reload()};
for(const el of document.querySelectorAll('[data-axis]')){
 const a=+el.dataset.axis;
 el.title='Rotate '+el.textContent+' by 90°';
 el.onclick=()=>{turn[a]=(turn[a]+1)%4;reload()};
}
for(const mode of ['fit','top','iso'])$(mode).onclick=()=>viewer[mode]();
$('minus').onclick=()=>viewer.zoom(.8);$('plus').onclick=()=>viewer.zoom(1.25);
function setHeight(h){
 height=h;
 for(const b of document.querySelectorAll('[data-height]')){
  const active=+b.dataset.height===h;
  b.classList.toggle('active',active);b.setAttribute('aria-pressed',active);
 }
 invalidate();
}
for(const b of document.querySelectorAll('[data-height]'))b.onclick=()=>setHeight(+b.dataset.height);
function setWalls(n){walls=Math.max(1,Math.min(6,n));$('walls').textContent=walls;invalidate()}
$('more').onclick=()=>setWalls(walls+1);$('less').onclick=()=>setWalls(walls-1);
$('infill').oninput=()=>{$('density').textContent=$('infill').value+'%';invalidate()};
$('material').onchange=$('supports').onchange=()=>invalidate();
$('defaults').onclick=()=>{
 setHeight(.2);setWalls(2);$('infill').value=15;$('infill').oninput();
 $('material').value='PLA';$('supports').checked=false;$('cost').value=20;clearTransform();reload();
};
$('prepare').onclick=()=>showPreview(false);$('preview').onclick=()=>showPreview(true);
function price(){if(job)$('price').textContent='$'+(Math.max(0,+$('cost').value)*job.grams/1000).toFixed(2)}
$('cost').oninput=price;
async function refreshLayer(){
 if(!job)return;
 const i=+$('layer').value,seq=++layerSeq;
 $('idx').textContent=i+' / '+job.layers;
 try{
  const layer=await (await request('layer',null,{'X-Job':job.id,'X-Layer':i-1})).json();
  if(seq!==layerSeq)return;
  $('z').textContent='Z '+layer.z.toFixed(2)+' mm';
  currentLayer=layer;plot($('paths'),layer);
 }catch(e){if(seq===layerSeq)message(e.message)}
}
let timer;
$('layer').oninput=()=>{clearTimeout(timer);timer=setTimeout(refreshLayer,25)};
new ResizeObserver(()=>{if(currentLayer&&!$('paths').hidden)plot($('paths'),currentLayer)}).observe($('paths'));
$('slice').onclick=()=>{
 if(job){
  $('warning').textContent=native()?'Klipper only. Confirm a 220 × 220 mm bed, PLA at 210 °C, a 60 °C bed and matching START_PRINT and END_PRINT macros. This file is incompatible with Bambu printers.':
  'Bambu Lab '+$('printer').value+' · Generic '+$('material').value+' · 0.4 mm nozzle · Textured PEI plate. Confirm the exact machine and material.';
  $('confirm').showModal();return;
 }
 run('Slicing plate…',async()=>{
  job=await (await request('slice',data)).json();
  $('layer').max=job.layers;$('layer').value=Math.ceil(job.layers/2);
  $('result').hidden=false;$('preview').disabled=false;
  $('count').textContent=job.layers+' layers';$('timeLabel').textContent=native()?'Motion only':'Est. time';
  $('time').textContent=job.time;$('weight').textContent=job.grams.toFixed(1)+' g';price();
  $('slice').innerHTML='Export G-code <span>↓</span>';
  showPreview(true);document.querySelector('.scroll').scrollTop=9999;
 });
};
function save(content,ext){
 const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([content]));
 a.download=filename.replace(/\.[^.]*$/,'')+'-strata.'+ext;a.click();
 setTimeout(()=>URL.revokeObjectURL(a.href),2000);
}
$('project').onclick=()=>run('Writing geometry…',async()=>save(await (await request('project',data)).blob(),'3mf'));
$('export').onclick=()=>save(mesh,'stl');
$('download').onclick=()=>{$('confirm').close();run('Exporting…',async()=>save(await (await request('download',null,{'X-Job':job.id})).blob(),'gcode'))};
$('cancel').onclick=()=>$('confirm').close();
$('guide').onclick=()=>$('help').showModal();$('close').onclick=()=>$('help').close();
$('sample').onclick=()=>{$('help').close();sample()};
run('Starting StrataPrint…',async()=>{
 const status=await (await request('status')).json();
 $('version').textContent='StrataPrint '+status.version+' · '+(status.bambu?'Bambu Studio detected':'Bambu Studio unavailable. See installation guide.');
 $('bambu').disabled=!status.bambu;
 setHeight(.2);await load(await (await request('sample')).arrayBuffer(),'Twist.stl');
});
