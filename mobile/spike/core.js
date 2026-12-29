/* ---------- small tools ---------- */
const $=s=>document.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];
const el=h=>{const t=document.createElement('template');t.innerHTML=h.trim();return t.content.firstElementChild};
const esc=s=>String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const clamp=(v,a,b)=>Math.min(b,Math.max(a,v));
const ic=(n,s=22)=>`<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[n]||''}</svg>`;
const wall=w=>`background-image:url(${IMG['w-'+w]||w})`;
const im=(n,c='')=>`<img src="${IMG[n]}" alt="" class="${c}" draggable="false">`;
const buzz=()=>{try{navigator.vibrate?.(12)}catch{}};
const uid=()=>'x'+Math.random().toString(36).slice(2,9);
const phone=$('#phone');

/* ---------- what's on the phone (kept in this browser; Start over forgets it) ---------- */
const APPS={
 browser:{name:'WadBrowser',img:'mark',kind:'Internet',note:'The web, with its own sign-ins'},
 notes:{name:'Notes',icon:'file-text',c:'#ffd84d',kind:'Office',note:'Writes plain text and Markdown'},
 obsidian:{name:'Obsidian',img:'a-obsidian',kind:'Office',note:'Linked notes in a vault'},
 terminal:{name:'Terminal',img:'a-terminal',kind:'Development',note:'In every wadspace',fixed:true},
 vscode:{name:'VS Code',img:'a-vscode',kind:'Development',note:'Code, with its extensions'},
 krita:{name:'Krita',img:'a-krita',kind:'Graphics',note:'Drawing and painting'},
 music:{name:'Music',icon:'music',c:'#ff5fa2',kind:'Multimedia',note:'Plays the music you give it'},
 lmms:{name:'LMMS',img:'a-lmms',kind:'Multimedia',note:'Makes music'}
};
const SITES={youtube:['YouTube','s-youtube'],gmail:['Gmail','s-gmail'],drive:['Drive','s-google-drive'],github:['GitHub','github'],claude:['Claude','claude'],firebase:['Firebase','s-google-firebase']};
const SYS={phone:['Phone','phone','#2fbf71'],messages:['Messages','message','#3d8bff'],camera:['Camera','camera','#5a5168'],files:['Files','folder','#f0a72e'],builder:['Builder','hammer','#8f5bff'],settings:['Settings','settings','#6d6480']};
const WALLS=['dunes','fjord','koi','skyline','circuit','lagoon','bloom','retro','silk','aurora','moss','ember','tide','mesa','orchard','duo'];
const H=36e5,DAY=24*H;
const fresh=()=>{const n=Date.now(),f=(id,parent,name,kind,ago,size,body='')=>({id,parent,name,kind,when:n-ago,size,body,trash:0});
 const w=(id,name,w,apps,sites,tag,o={})=>({id,name,wall:w,apps,sites,tag,key:'Personal',tools:[],folders:[],start:'home',opens:'screen',can:{net:true,camera:false,mic:false,place:false},ads:true,addr:true,built:true,trash:0,...o});
 return {v:1,wall:'silk',lockwall:'silk',
 ws:[
  w('everyday','Everyday','dunes',['browser'],['youtube','gmail'],'',{start:'browser'}),
  w('study','Study','fjord',['browser','notes'],['drive'],'Work',{folders:['thesis'],tools:['claudecode'],key:'University'}),
  w('listen','Listen','koi',['music','browser'],['youtube'],'',{folders:['music'],start:'music'}),
  w('work','Work','skyline',['browser','notes'],['gmail','drive'],'Work',{key:'Work',folders:['docs']}),
  w('code','Code','circuit',['browser','vscode'],['github','claude'],'Work',{tools:['claudecode','gh'],key:'Work'}),
  w('sketch','Sketchbook','bloom',['krita'],[],'Creative',{folders:['pics']}),
  w('beats','Beats','retro',['lmms','music'],[],'Creative',{folders:['music']}),
  w('trip','Lisbon trip','lagoon',['browser','notes'],[],'',{can:{net:true,camera:true,mic:false,place:true}})],
 home:[[{t:'clock'},{t:'ws',id:'everyday',big:1},{t:'ws',id:'study',big:1},{t:'ws',id:'listen',big:1},{t:'ws',id:'work'},{t:'ws',id:'code'},{t:'app',id:'builder'},{t:'app',id:'settings'}],
  [{t:'ws',id:'trip',big:1},{t:'group',id:'g1',name:'Creative',items:[{t:'ws',id:'sketch'},{t:'ws',id:'beats'}]}]],
 dock:[{t:'app',id:'phone'},{t:'app',id:'messages'},{t:'app',id:'files'},{t:'app',id:'camera'}],
 files:[
  f('docs','','Documents','dir',2*H),f('pics','','Pictures','dir',5*H),f('music','','Music','dir',9*DAY),f('down','','Downloads','dir',DAY),
  f('thesis','docs','Thesis','dir',3*H),f('recipes','docs','Recipes','dir',6*DAY),
  f('shop','docs','Shopping list.txt','text',40*6e4,'1 KB','Oat milk\nCoffee\nLemons\nTin of tomatoes\nBatteries (AA)\n\nAsk Mina if we need bread'),
  f('hol','docs','Holiday plan.md','text',2*H,'2 KB','# Lisbon, five days\n\nDay 1: arrive, walk along the river\nDay 2: the old tram, then the castle\nDay 3: train to Sintra\nDay 4: beach if it is warm\nDay 5: market, then home\n\nStill to book: the train'),
  f('rent','docs','Rent agreement.pdf','pdf',12*DAY,'184 KB','Rent agreement|This agreement is between the tenant and the owner of the flat at 14 Harbour Row.|The rent is due on the first day of each month. The tenant gives two months of notice before leaving.|Repairs to the roof, the pipes and the heating are the owner\u2019s to pay for.|The tenant may keep one cat.'),
  f('ch1','thesis','Chapter 1.md','text',3*H,'14 KB','# Chapter 1: Why small tools last\n\nA tool that does one thing is easy to replace, and so it rarely has to be.\n\nThis chapter follows three workshops over forty years and asks which of their tools were still in use at the end.'),
  f('src','thesis','Sources.txt','text',2*DAY,'3 KB','To read again:\n- the workshop interviews, part 2\n- notes from the archive visit\n\nTo ask for:\n- the 1984 inventory'),
  f('pan','recipes','Pancakes.txt','text',6*DAY,'1 KB','200 g flour\n2 eggs\n300 ml milk\nA pinch of salt\n\nRest it for 20 minutes. Thin layer, hot pan.'),
  f('chi','recipes','Chilli.md','text',30*DAY,'1 KB','# Chilli\n\nBrown the onions slowly. Add the spices before the tomatoes.\nTwo hours, lid half on.'),
  f('p1','pics','Dunes at dusk.jpg','img',5*H,'2.1 MB','mesa'),f('p2','pics','Harbour.jpg','img',DAY,'1.8 MB','tide'),f('p3','pics','Forest walk.jpg','img',3*DAY,'2.6 MB','moss'),
  f('m1','music','Slow Tide.mp3','snd',9*DAY,'6.2 MB','tide'),f('m2','music','Paper Lanterns.mp3','snd',9*DAY,'5.1 MB','ember'),f('m3','music','Night Bus.mp3','snd',20*DAY,'7.4 MB','skyline'),
  f('lec','down','Lecture 04.pdf','pdf',DAY,'3.2 MB','Lecture 04|Measuring how long things last.|Last week we counted what was thrown away. This week we count what was kept, and ask who kept it.|Read before Thursday: the first interview.'),
  f('zip','down','holiday-photos.zip','zip',4*DAY,'48 MB'),
  {...f('old','docs','Old list.txt','text',8*DAY,'1 KB','Paint\nBrushes\nMasking tape'),trash:n-2*DAY},{...f('bl','pics','Blurry.jpg','img',8*DAY,'2.0 MB','duo'),trash:n-3*DAY}],
 q:{wifi:true,bt:true,torch:false,dnd:false,rot:false,air:false,save:false,bri:85,vol:60},
 notes:[
  {id:'n1',ws:'everyday',app:'WadBrowser',title:'Holiday-photos.zip downloaded',text:'48 MB, in Downloads',go:'app:files'},
  {id:'n2',sys:'messages',app:'Messages',title:'Mina',text:'Are you still coming at 7?',go:'app:messages'},
  {id:'n3',ws:'study',app:'Terminal',title:'Claude Code has finished',text:'Checked the sources in Chapter 1',go:'ws:study'}],
 chat:[['Can you bring the big pan on Saturday?',0],['Yes, and the lids',1],['Are you still coming at 7?',0]],
 o:{open:'covers',addr:'bottom'}}};
const KEY='wados-mobile-spike';
let D;try{D=JSON.parse(localStorage.getItem(KEY))}catch{}
if(!D||D.v!==1)D=fresh();
let saveT;const save=()=>{clearTimeout(saveT);saveT=setTimeout(()=>{try{localStorage.setItem(KEY,JSON.stringify(D))}catch{}},250)};
const ws=id=>D.ws.find(w=>w.id===id),file=id=>D.files.find(f=>f.id===id),live=()=>D.ws.filter(w=>!w.trash);
const ago=t=>{const m=Math.round((Date.now()-t)/6e4);return m<1?'Just now':m<60?m+' min ago':m<1440?Math.round(m/60)+' h ago':m<2880?'Yesterday':Math.round(m/1440)+' days ago'};

/* ---------- pictures of things ---------- */
const appIcon=(id,s=26)=>{const a=APPS[id];return a.img?`<img src="${IMG[a.img]}" alt="" style="width:${s}px;height:${s}px" draggable="false">`:`<span style="color:${a.c};display:grid">${ic(a.icon,s)}</span>`};
const siteIcon=(id,s=26)=>`<img src="${IMG[SITES[id][1]]}" alt="" style="width:${s}px;height:${s}px" draggable="false">`;
const mainIcon=w=>w.icon||(w.start!=='home'&&w.apps.includes(w.start)?w.start:w.apps[0]||'terminal');
const wsTile=w=>{const a=APPS[mainIcon(w)];return `<span class="tl ws" style="${wall(w.wall)}">${a.img?im(a.img):`<img src="${chip(a)}" alt="" draggable="false">`}</span>`};
const chip=a=>'data:image/svg+xml,'+encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="-3 -3 30 30"><rect x="-3" y="-3" width="30" height="30" rx="8" fill="#140d22"/><g fill="none" stroke="${a.c}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${ICONS[a.icon]}</g></svg>`);
const sysTile=id=>`<span class="tl" style="background:${SYS[id][2]}">${ic(SYS[id][1],28)}</span>`;
const cover=w=>`<span class="cv" style="${wall(w.wall)}">${tasks.some(t=>t.key==='ws:'+w.id)?'<em>Open</em>':''}<span class="aps">${w.apps.slice(0,4).map(a=>appIcon(a,22)).join('')}</span><strong class="el">${esc(w.name)}</strong></span>`;

/* ---------- the size of the phone, on a computer and on a phone ---------- */
let S=1;const real=matchMedia('(max-width:600px)');
const W=()=>phone.clientWidth,HH=()=>phone.clientHeight;
function fit(){document.documentElement.classList.toggle('real',real.matches);
 if(real.matches){S=1;$('#slot').style.cssText='';$('#body').style.transform=''}
 else{S=Math.min(1.15,(innerHeight-24)/820);$('#slot').style.cssText=`width:${380*S}px;height:${820*S}px`;$('#body').style.transform=`scale(${S})`}
 if(typeof drawHome==='function')drawHome()}
const pt=e=>{const r=phone.getBoundingClientRect();return{x:(e.clientX-r.left)/S,y:(e.clientY-r.top)/S}};
const box=n=>{const r=n.getBoundingClientRect(),p=phone.getBoundingClientRect();return{x:(r.left-p.left)/S,y:(r.top-p.top)/S,w:r.width/S,h:r.height/S}};

/* one drag: start(p) may say no; move(dx,dy,p,v); end(dx,dy,v) */
function drag(node,start,move,end){node.addEventListener('pointerdown',e=>{if(e.button)return;const a=pt(e);if(start&&start(a,e)===false)return;
 let l=a,t=performance.now(),vx=0,vy=0,id=e.pointerId;
 const mv=e=>{if(e.pointerId!==id)return;const p=pt(e),n=performance.now(),d=Math.max(1,n-t);vx=.6*vx+.4*(p.x-l.x)/d;vy=.6*vy+.4*(p.y-l.y)/d;l=p;t=n;move(p.x-a.x,p.y-a.y,p,{x:vx,y:vy})};
 const up=e=>{if(e.pointerId!==id)return;removeEventListener('pointermove',mv);removeEventListener('pointerup',up);removeEventListener('pointercancel',up);
  if(performance.now()-t>90)vx=vy=0;end(l.x-a.x,l.y-a.y,{x:vx,y:vy},e.type==='pointercancel')};
 addEventListener('pointermove',mv);addEventListener('pointerup',up);addEventListener('pointercancel',up)})}
/* the mouse drags lists, as a finger does */
let quiet=0;
phone.addEventListener('pointerdown',e=>{if(e.pointerType!=='mouse'||e.target.closest('input,textarea'))return;const s=e.target.closest('.sc,.web,.tm,.msg,.chips,.qb,.ais,.gc');if(!s)return;
 const x=e.clientX,y=e.clientY,l=s.scrollLeft,t=s.scrollTop;
 const mv=e=>{if(Math.hypot(e.clientX-x,e.clientY-y)>7*S)quiet=Date.now();s.scrollLeft=l-(e.clientX-x)/S;s.scrollTop=t-(e.clientY-y)/S};
 const up=()=>{removeEventListener('pointermove',mv);removeEventListener('pointerup',up)};addEventListener('pointermove',mv);addEventListener('pointerup',up)});
phone.addEventListener('contextmenu',e=>e.preventDefault());phone.addEventListener('dragstart',e=>e.preventDefault());

/* taps: data-a="name:argument". holds: data-h, the same */
const A={};let heldAt=0,ate=false;   /* ate: this touch was a hold, so its end isn't a tap */
addEventListener('pointerdown',()=>ate=false,true);
const run=(s,n,e)=>{const i=s.indexOf(':'),k=i<0?s:s.slice(0,i);A[k]?.(i<0?'':s.slice(i+1),taskOf(n),n,e)};
const taskOf=n=>{const w=n.closest('.win'),s=n.closest('.surf');return tasks.find(t=>t.el===w)||tasks.find(t=>t.el===s)||null};
phone.addEventListener('click',e=>{if(ate||Date.now()-quiet<60||Date.now()-heldAt<350){e.preventDefault();return}const n=e.target.closest('[data-a]');if(n){clicked=Date.now();run(n.dataset.a,n,e)}});
/* a browser can lose the click of a tap that comes right after a swipe; then the tap itself counts */
let clicked=0;{let d=null;phone.addEventListener('pointerdown',e=>{d=e.pointerType==='touch'?{n:e.target.closest('[data-a]'),x:e.clientX,y:e.clientY,t:Date.now()}:null});
 phone.addEventListener('pointerup',e=>{const s=d;d=null;if(!s?.n||e.target.closest('[data-a]')!==s.n||Math.hypot(e.clientX-s.x,e.clientY-s.y)>9)return;
  setTimeout(()=>{if(ate||clicked>=s.t||quiet>=s.t||heldAt>=s.t||s.t-heldAt<350||!s.n.isConnected)return;heldAt=Date.now();run(s.n.dataset.a,s.n,e)},90)})}
phone.addEventListener('pointerdown',e=>{const n=e.target.closest('[data-h]');if(!n)return;const a=pt(e);
 const t=setTimeout(()=>{done();buzz();ate=true;run(n.dataset.h,n,e)},e.button?0:430);
 const mv=e=>{const p=pt(e);if(Math.hypot(p.x-a.x,p.y-a.y)>9)done()},done=()=>{clearTimeout(t);removeEventListener('pointermove',mv);removeEventListener('pointerup',done);removeEventListener('pointercancel',done)};
 addEventListener('pointermove',mv);addEventListener('pointerup',done);addEventListener('pointercancel',done)});

/* ---------- menu, sheet, words at the bottom ---------- */
let menuDo=[],sheetDone=null,toastT;
function menu(items,r){closeMenu();menuDo=items.map(i=>i[2]);const m=el(`<div id="menu" role="menu">${items.map((i,k)=>`<button role="menuitem" class="${i[3]||''}" data-a="pickm:${k}">${ic(i[0],20)}<span>${esc(i[1])}</span></button>`).join('')}</div>`);
 phone.append(m);const h=m.offsetHeight,up=r.y+r.h+h+16>HH()-20;m.style.left=clamp(r.x+r.w/2-108,12,W()-228)+'px';m.style.top=Math.max(40,up?r.y-h-10:r.y+r.h+10)+'px';m.style.setProperty('--ox',clamp(r.x+r.w/2-m.offsetLeft,0,216)+'px');m.style.setProperty('--oy',up?'100%':'0');
 $('#scrim').classList.add('on','clear')}
function closeMenu(){$('#menu')?.remove();if(!$('#sheet').classList.contains('on'))$('#scrim').classList.remove('on','clear')}
A.pickm=k=>{const f=menuDo[k];closeMenu();f?.()};
const quietly=()=>$('#toast').classList.remove('on');
function sheet(html,done){closeMenu();quietly();const s=$('#sheet');s.innerHTML=html;s.classList.add('on');sheetDone=done||null;$('#scrim').classList.remove('clear');$('#scrim').classList.add('on')}
function closeSheet(){$('#sheet').classList.remove('on');$('#scrim').classList.remove('on','clear');sheetDone=null;if(document.activeElement?.closest?.('#sheet'))document.activeElement.blur()}
A.close=closeSheet;$('#scrim').onclick=()=>{if(ate||Date.now()-heldAt<350)return;closeMenu();closeSheet()};
A.sheetok=()=>{const f=sheetDone,i=$('#sheet input');const v=i?i.value.trim():'';closeSheet();f?.(v)};
const ask=(title,text,yes,f,bad=true)=>sheet(`<h2>${esc(title)}</h2>${text?`<p>${esc(text)}</p>`:''}<div class="bt"><button class="btn" data-a="close">Cancel</button><button class="btn ${bad?'del':'go'}" data-a="sheetok">${esc(yes)}</button></div>`,f);
const askName=(title,v,yes,f)=>{sheet(`<h2 style="margin-bottom:14px">${esc(title)}</h2><input class="fld" id="fname" inputmode="none" autocomplete="off" aria-label="Name" value="${esc(v)}" data-go="sheetok"><div class="bt"><button class="btn" data-a="close">Cancel</button><button class="btn go" data-a="sheetok">${esc(yes)}</button></div>`,x=>x&&f(x));const i=$('#fname');i.focus({preventScroll:true});const d=v.lastIndexOf('.');i.setSelectionRange(0,d>0?d:v.length)};
const choose=(title,list,f)=>{sheet(`<h2>${esc(title)}</h2><div class="sc" style="margin-top:8px">${list.map((l,i)=>`<button class="row ${l.on?'on':''}" data-a="chose:${i}">${l.pic||`<span class="ico">${ic(l.icon||'circle')}</span>`}<div><b>${esc(l.name)}</b>${l.note?`<small>${esc(l.note)}</small>`:''}</div>${'on' in l?`<span class="ck">${ic('check',16)}</span>`:''}</button>`).join('')}</div>`);A.chose=i=>{closeSheet();f(list[i].v,list[i])}};
let undo=null;
function toast(t,u){undo=u||null;$('#toast').innerHTML=`<span>${esc(t)}</span>${u?'<button data-a="undo">Undo</button>':''}`;$('#toast').classList.add('on');clearTimeout(toastT);toastT=setTimeout(()=>$('#toast').classList.remove('on'),u?5000:2600)}
A.undo=()=>{$('#toast').classList.remove('on');undo?.()};

/* ---------- spaces: Home and the open wadspaces ----------
   A space has a home screen and open apps. Home is one like any other, except that nothing closes it:
   its apps are the phone's own (Files, Settings and so on). at is the one on the screen. */
const HOME={key:'home',home:true,ws:null,s:{ran:[],app:null},el:$('#hs')};
const tasks=[];let at=HOME,moving=0,focusKey='';   /* tasks: open wadspaces, and Home's open apps (sys) */
const ov={on:false,t:null,f:0,pos:0};
const surfs=$('#surfs'),setT=(t,x,y,s,r)=>{t.el.style.transform=`translate3d(${x}px,${y}px,0) scale(${s})`;t.el.style.borderRadius=r/s+'px'};
const spaces=()=>[HOME,...tasks.filter(t=>t.ws)],sysNow=()=>at===HOME&&HOME.s.app?tasks.find(t=>t.sys===HOME.s.app):null;
const nameOf=t=>t.home?'Home':ws(t.ws).name,wallOf=t=>wall(t.home?D.wall:ws(t.ws).wall);
const appName=(t,a)=>t.home?SYS[a][0]:APPS[a].name,appPic=(t,a,s)=>t.home?`<span class="sy" style="width:${s}px;height:${s}px;background:${SYS[a][2]}">${ic(SYS[a][1],s*.62)}</span>`:appIcon(a,s);
/* only the space you're in is on the screen */
function place(){spaces().forEach(t=>{t.el.classList.toggle('gone',t!==at);t.el.classList.toggle('off',t!==at);t.el.style.zIndex='';t.el.style.opacity=1;setT(t,0,0,1,0)})}
function pips(on,t){const p=$('#pips');if(on){const c=icur(t);p.innerHTML=`<i class="${c?'':'on'}" style="${wallOf(t)}">${ic('house',18)}</i>`+t.s.ran.map((a,i)=>`<i class="${i+1===c?'on':''}">${appPic(t,a,20)}</i>`).join('')}p.classList.toggle('on',on)}
let pipT;const flash=t=>{pips(true,t);clearTimeout(pipT);pipT=setTimeout(()=>pips(false),900)};
/* the tile on the home screen that something shrinks into */
function tileOf(key){const n=$$('#pages .pg')[page]?.querySelector(`[data-k="${key}"] .tl,[data-k="${key}"] .cv`)||$(`#dock [data-k="${key}"] .tl`);return n?box(n):null}
/* another space comes onto the screen, out of the thing that was tapped */
function goInto(t,from){const old=at;if(old===t)return;hideKbd();phone.classList.remove('an');const r=from&&box(from);at=t;
 spaces().forEach(o=>{o.el.classList.toggle('gone',o!==t&&o!==old);o.el.classList.toggle('off',o!==t);o.el.style.zIndex=o===t?2:1});
 if(r){const s=r.w/W();setT(t,r.x+r.w/2-W()/2,r.y+r.h/2-HH()/2,s,20)}else setT(t,0,0,.9,30);t.el.style.opacity=r?.2:0;t.el.offsetWidth;
 phone.classList.add('an');t.el.style.opacity=1;setT(t,0,0,1,0);who();settled();hush()}
let placeT;const settled=()=>{clearTimeout(placeT);placeT=setTimeout(place,440)};
function goHome(){if(focusEnd){toast('Focus is on. Calls still come through.');itrack(at,{anim:true});return}hideKbd();
 if(at===HOME){if(HOME.s.app||ov.on)innerHome(HOME);else setPage(0);return}
 const t=at;if(ov.on)closeOv();drawHome();HOME.s.app=null;itrack(HOME);at=HOME;spaces().forEach(o=>{o.el.classList.toggle('gone',o!==t&&o!==HOME);o.el.classList.toggle('off',o!==HOME);o.el.style.zIndex=o===t?2:1});setT(HOME,0,0,1,0);HOME.el.style.opacity=1;
 const r=tileOf(t.key)||{x:W()/2-20,y:HH()*.6,w:40,h:40},s=r.w/W();t.el.offsetWidth;phone.classList.add('an');setT(t,r.x+r.w/2-W()/2,r.y+r.h/2-HH()/2,s,20);t.el.style.opacity=0;who();settled();hush()}
function open(key,from){if(focusEnd&&key!==focusKey){closeMenu();toast('Focus is on. Calls still come through.');return}closeMenu();closeSheet();closeDrawer();closeShade();
 const [k,id]=key.split(':');if(k==='ws'&&!ws(id))return;const same=ov.on&&(k==='ws'?ov.t.key===key:ov.t===HOME);let t=tasks.find(t=>t.key===key);const isNew=!t;
 if(k==='app'){if(isNew){t={key,sys:id,ws:null,s:{},el:el(`<div class="win" data-w="${id}"></div>`)};t.el.style.visibility='hidden';t.draw=()=>paint(t);tasks.push(t);HOME.el.append(t.el);t.draw()}
  if(at===HOME){showApp(HOME,id,from)}else{if(ov.on)closeOv();if(isNew)HOME.s.ran.push(id);HOME.s.app=id;itrack(HOME);goInto(HOME,from)}return t}
 if(same){closeOv();return t}if(ov.on)closeOv();
 if(isNew){t={key,ws:id,sys:null,s:{},el:el('<section class="surf"></section>')};t.el.setAttribute('aria-label',ws(id).name);tasks.push(t);surfs.append(t.el);
  const w=ws(id);t.s.app=w.start!=='home'&&(w.apps.includes(w.start)||w.start==='terminal')?w.start:null;t.s.ran=t.s.app?[t.s.app]:[];t.draw=o=>paint(t,o);t.draw();itrack(t)}
 goInto(t,from);if(isNew){drawHome();if(ws(id).opens==='focus')startFocus(ws(id).mins||25)}hush();return t}
A.open=(k,t,n)=>open(k,n.querySelector?.('.tl,.cv'));
function stop(t){if(t.sys){closeApp(HOME,t.sys);itrack(HOME);return}const i=tasks.indexOf(t);if(i<0)return;if(ov.on&&ov.t===t)ovOff();tasks.splice(i,1);t.el.remove();if(at===t){at=HOME;place();itrack(HOME);hush()}drawHome();draw('builder');if(ov.on)drawOv()}
const stopAll=()=>{ovOff();[...tasks].forEach(stop);HOME.s.app=null;at=HOME;place();itrack(HOME)};
const draw=k=>{const t=tasks.find(t=>t.key==='app:'+k);t?.draw()};
const drawWs=id=>tasks.find(t=>t.ws===id)?.draw();
const mem=w=>210+(tasks.find(t=>t.ws===w.id)?.s.ran.length||0)*95;

/* the bar at the bottom moves inside the space you're in: along to its next open app, up to its home screen,
   up and hold for its switcher. On its home screen, up is the switcher too */
{let ax,slow,T,f0;drag($('#nav'),()=>{ax=null;clearTimeout(slow);T=at;f0=ov.on?ov.f:null;if(lockOn||callOn)return false;closeMenu();if($('#sheet').classList.contains('on')){closeSheet();return false}if(shadeOpen){closeShade();return false}if(drawerOpen){closeDrawer();return false}},
 (dx,dy,p,v)=>{if(f0!==null){if(f0===1&&ov.on&&dy<-7){ax='y';ov.f=clamp(1+dy/(HH()*.5),0,1);itrack(ov.t)}return}if(ov.on)return;
  if(!ax){if(Math.hypot(dx,dy)<7)return;ax=Math.abs(dx)>Math.abs(dy)?'x':'y';if(ax==='x'){moving=1;pips(true,T)}hideKbd()}
  const c=icur(T),n=T.s.ran.length;
  if(ax==='x'){const end=(c===0&&dx>0)||(c===n&&dx<0);itrack(T,{x:end?dx*.25:dx})}
  else{itrack(T,{x:c?dx:0,y:c?Math.min(-1,dy):Math.min(0,dy)});clearTimeout(slow);if(dy<-90)slow=setTimeout(()=>{moving=0;showOv(T)},Math.abs(v.y)<.25?190:330)}},
 (dx,dy,v)=>{clearTimeout(slow);moving=0;
  if(f0!==null){if(!ov.on)return;if(f0===1)settle(!ax||dy<-60||v.y<-.3?base():1);else if(dy<-30||Math.hypot(dx,dy)<8)goInner(ov.t,0);return}if(ov.on)return;
  const c=icur(T);if(!ax){if(c)innerHome(T);else flash(T);return}
  if(ax==='x'){goInner(T,clamp(c+(dx<-W()*.3||v.x<-.35?1:dx>W()*.3||v.x>.35?-1:0),0,T.s.ran.length));flash(T);return}
  if(!c){if(dy>-40)itrack(T,{anim:true});else if(T.ws&&D.o.up==='home'&&!focusEnd)goHome();else showOv(T);return}
  if(dy<-70||v.y<-.4)innerHome(T);else itrack(T,{anim:true})})}

/* back: from either edge */
{let side;const bk=$('#bk');$$('.edge').forEach(n=>drag(n,()=>{side=n.classList.contains('l')?1:-1;if(at===HOME&&!HOME.s.app&&!ov.on)return false},(dx,dy,p)=>{const d=clamp(dx*side,0,80);bk.style.cssText=`opacity:${d/50};top:${p.y-20}px;${side>0?'left':'right'}:${d*.5-24}px;transform:scale(${d>50?1.1:.8})`},
 (dx)=>{bk.style.cssText='';if(dx*side>50)back();else if(Math.abs(dx)<6){const r=n.getBoundingClientRect();n.style.display='none';document.elementFromPoint(side>0?r.right-4:r.left+4,lastY)?.click?.();n.style.display=''}}));
 let lastY=0;addEventListener('pointerdown',e=>lastY=e.clientY,true)}
function back(){if($('#menu'))return closeMenu();if($('#sheet').classList.contains('on'))return closeSheet();if(kbdOn)return hideKbd();if(shadeOpen)return closeShade();if(drawerOpen)return closeDrawer();if(ov.on)return ov.f===1?settle(base()):closeOv();
 if(at.ws){goBack(at);return}const t=sysNow();if(!t)setPage(0);else if(!goBack(t))innerHome(HOME)}
A.back=()=>back();

/* ---------- keyboard ---------- */
let kbdOn=false,fldNow=null,shift=0,sym=false;
const WORDS='the to and that this there then they them thanks tomorrow today time coffee lemons list lisbon library late later learn long milk morning market meet meeting mina more music need never night notes now ok on one open or order over pan please perhaps read really right saturday see soon sorry sources still sunday sure weather week what when where which will with work would write yes yesterday you your bread batteries beach before book bring because back chapter check can call could day dinner do done evening five for friday from get give good great have hello help here holiday home how idea is it just know last'.split(' ');
const ROWS=[['qwertyuiop','asdfghjkl','zxcvbnm'],['1234567890','@#€_&-+()','*"\':;!?']];
function drawKbd(){const r=ROWS[sym?1:0],b=c=>`<button data-c="${esc(c)}">${esc(shift&&!sym?c.toUpperCase():c)}</button>`,ta=fldNow?.tagName==='TEXTAREA';
 $('#kbd').innerHTML=`<div class="sg"></div><div class="r">${[...r[0]].map(b).join('')}</div><div class="r" style="padding:0 ${sym?0:16}px">${[...r[1]].map(b).join('')}</div>
 <div class="r"><button class="w ${shift?'on':''}" data-c="shift" aria-label="Shift">${sym?'':ic('shift',20)}</button>${[...r[2]].map(b).join('')}<button class="w" data-c="del" aria-label="Delete">${ic('delete',20)}</button></div>
 <div class="r"><button class="w" data-c="sym">${sym?'ABC':'?123'}</button><button data-c=",">,</button><button class="sp" data-c=" ">English</button><button data-c=".">.</button><button class="w ${ta?'':'go'}" data-c="enter" aria-label="${ta?'New line':'Go'}">${ic(ta?'enter':fldNow?.dataset.go==='search'?'search':'arrow-right',20)}</button></div>`;suggest()}
function suggest(){const s=$('#kbd .sg');if(!s||!fldNow)return;const v=fldNow.value.slice(0,fldNow.selectionStart),w=(v.match(/[A-Za-z]+$/)||[''])[0].toLowerCase(),L=w?WORDS.filter(x=>x.startsWith(w)&&x!==w).slice(0,3):['the','I','thanks'];
 s.innerHTML=L.map(x=>`<button data-w="${x}">${x}</button>`).join('')+(L.length?'':'<span style="flex:1"></span>')+`<button class="ib" data-c="hide" aria-label="Hide keyboard">${ic('chevron-down')}</button>`}
function put(t,del=0){const f=fldNow;if(!f)return;let a=f.selectionStart,b=f.selectionEnd;if(del&&a===b)a=Math.max(0,a-del);f.setRangeText(t,a,b,'end');f.dispatchEvent(new Event('input',{bubbles:true}))}
$('#kbd').addEventListener('pointerdown',e=>{e.preventDefault();ate=true;const b=e.target.closest('button');if(!b)return;const c=b.dataset.c;
 if(b.dataset.w){const w=(fldNow.value.slice(0,fldNow.selectionStart).match(/[A-Za-z]+$/)||[''])[0];const cap=w&&w[0]!==w[0].toLowerCase()&&b.dataset.w;put((cap?cap[0].toUpperCase()+cap.slice(1):b.dataset.w)+' ',w.length);suggest();return}
 if(c==='shift'){if(!sym){shift=shift?0:1;drawKbd()}}else if(c==='sym'){sym=!sym;drawKbd()}else if(c==='hide')hideKbd();
 else if(c==='del'){put('',1);suggest();let n=setTimeout(()=>{n=setInterval(()=>put('',1),60)},400);addEventListener('pointerup',()=>{clearTimeout(n);clearInterval(n);suggest()},{once:true})}
 else if(c==='enter')enter();else{put(shift&&!sym?c.toUpperCase():c);if(shift){shift=0;drawKbd()}else suggest()}});
$('#kbd').addEventListener('mousedown',e=>e.preventDefault());
/* Return in one line of text does the thing and puts the keyboard away; in a document it's a new line */
function enter(){const f=fldNow;if(!f)return;if(f.tagName==='TEXTAREA'){put('\n');return}const g=f.dataset.go;hideKbd();if(g)run(g,f)}
phone.addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target.tagName==='INPUT'){e.preventDefault();enter()}});
phone.addEventListener('focusin',e=>{if(!e.target.matches('input,textarea'))return;fldNow=e.target;sym=false;shift=fldNow.value?0:fldNow.dataset.low!==undefined?0:1;kbdOn=true;drawKbd();$('#kbd').classList.add('on');phone.classList.add('kbon');phone.style.setProperty('--kb','286px');const f=e.target;setTimeout(()=>{if(fldNow===f&&f.closest('.sc'))f.scrollIntoView({block:'nearest'})},260)});
phone.addEventListener('focusout',()=>setTimeout(()=>{if(!document.activeElement?.matches?.('#phone input,#phone textarea'))kbdAway()},0));
function kbdAway(){kbdOn=false;fldNow=null;$('#kbd').classList.remove('on');phone.classList.remove('kbon');phone.style.setProperty('--kb','0px')}
function hideKbd(){if(document.activeElement?.matches?.('#phone input,#phone textarea'))document.activeElement.blur();kbdAway()}
drag($('#kbd'),null,()=>{},(dx,dy)=>{if(dy>60&&Math.abs(dx)<80)hideKbd()});
