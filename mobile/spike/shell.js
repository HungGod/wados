/* ---------- status, clock ---------- */
const hm=()=>{const d=new Date();return d.getHours()+':'+String(d.getMinutes()).padStart(2,'0')};
const dt=()=>new Date().toLocaleDateString('en-GB',{weekday:'long',day:'numeric',month:'long'});
function who(){const w=!ov.on&&at.ws&&ws(at.ws),h=`<span>${lockOn?'':hm()}</span>${w&&!shadeOpen&&!lockOn&&!drawerOpen?`<button id="who" data-a="about:${w.id}" aria-label="About this wadspace"><i style="${wall(w.wall)}"></i><span class="el">${esc(w.name)}</span></button>`:''}${focusEnd?`<button id="who" data-a="focusinfo">${ic('timer',15)}<span>${left()}</span></button>`:''}<span class="sp"></span>${D.q.dnd?ic('ban',15):''}${D.q.torch?ic('torch',15):''}${D.q.bt?ic('bluetooth',15):''}${ic(D.q.air?'plane':D.q.wifi?'wifi':'wifi-off',17)}<span>97%</span>`;if(h!==who.h)$('#status').innerHTML=who.h=h}   /* drawn only when it changed, or a tap on it can be lost */
/* the status bar lets a pull through to the shade, but its pill can be tapped */
$('#status').style.pointerEvents='auto';

/* ---------- home ---------- */
let page=0,rowsN=6;
const kOf=i=>i.t==='ws'?'ws:'+i.id:i.t==='app'?'app:'+i.id:i.t==='group'?'group:'+i.id:'clock';
const cells=i=>i.t==='clock'?4:i.big?4:1;
function itemHtml(i){const k=kOf(i);
 if(i.t==='clock')return `<div class="it wide" data-k="clock"><b>${hm()}</b><span>${dt()}</span></div>`;
 if(i.t==='group')return `<button class="it" data-k="${k}"><span class="tl gp">${i.items.slice(0,4).map(x=>x.t==='ws'?`<i style="${wall(ws(x.id)?.wall||'duo')}"></i>`:`<i style="background:${SYS[x.id][2]}"></i>`).join('')}</span><span class="lb el">${esc(i.name)}</span></button>`;
 if(i.t==='app')return `<button class="it" data-k="${k}">${sysTile(i.id)}<span class="lb el">${SYS[i.id][0]}</span></button>`;
 const w=ws(i.id),o=tasks.some(t=>t.ws===i.id);if(!w)return '';
 return i.big&&D.o.open==='covers'?`<button class="it big" data-k="${k}">${cover(w)}</button>`:`<button class="it" data-k="${k}">${wsTile(w)}${o?'<i class="run"></i>':''}<span class="lb el">${esc(w.name)}</span></button>`}
/* how many rows the things on a page need, placed the way the grid places them */
function need(list){const g=[];let m=0;const free=(r,c,w,h)=>{for(let y=0;y<h;y++)for(let x=0;x<w;x++)if(c+x>3||(g[r+y]||[])[c+x])return false;return true};
 for(const i of list){const big=i.big&&D.o.open==='covers',w=i.t==='clock'?4:big?2:1,h=big?2:1;out:for(let r=0;;r++)for(let c=0;c<4;c++)if(free(r,c,w,h)){for(let y=0;y<h;y++)for(let x=0;x<w;x++)(g[r+y]=g[r+y]||[])[c+x]=1;m=Math.max(m,r+h);break out}}return m}
function tidy(){const seen=new Set(),ok=i=>{if(i.t==='ws'&&(!ws(i.id)||ws(i.id).trash))return false;const k=kOf(i);if(seen.has(k))return false;seen.add(k);return true};
 const clean=l=>l.filter(i=>{if(i.t==='group'){i.items=i.items.filter(ok);return i.items.length>0}return ok(i)}).map(i=>i.t==='group'&&i.items.length===1?i.items[0]:i);
 D.dock=clean(D.dock);D.home=D.home.map(clean);
 for(let p=0;p<D.home.length;p++)while(D.home[p].length>1&&need(D.home[p])>rowsN){const x=D.home[p].pop();(D.home[p+1]=D.home[p+1]||[]).unshift(x)}
 if(!held)D.home=D.home.filter((p,i)=>p.length||!i);page=clamp(page,0,D.home.length-1)}
function drawHome(){if(!W())return;const h=HH()-128-40,cell=Math.max(88,Math.min(104,(W()-28)/4+10));rowsN=Math.max(3,Math.floor(h/cell));phone.style.setProperty('--cell',Math.min(112,Math.floor(h/rowsN))+'px');
 tidy();const n=$('#home .wall');n.style.cssText=wall(D.wall);
 $('#pages').innerHTML=D.home.map((p,i)=>`<div class="pg" data-p="${i}">${p.map(itemHtml).join('')}</div>`).join('');
 $('#dock').innerHTML=D.dock.map(itemHtml).join('');setPage(page,false);save()}
function setPage(p,an=true){page=clamp(p,0,D.home.length-1);const n=$('#pages');n.classList.toggle('an',an);n.style.transform=`translate3d(${-page*W()}px,0,0)`;$('#dots').innerHTML=D.home.length>1?D.home.map((_,i)=>`<i class="${i===page?'on':''}"></i>`).join(''):''}
const spot=k=>{for(const l of [...D.home,D.dock]){const i=l.findIndex(x=>kOf(x)===k);if(i>=0)return[l,i]}for(const l of [...D.home,D.dock])for(const g of l)if(g.t==='group'){const i=g.items.findIndex(x=>kOf(x)===k);if(i>=0)return[g.items,i,g]}return null};

/* hold: it lifts with its menu. move while holding: it goes with your finger */
let held=null;
function tapItem(k,n){if(k==='clock')return;if(k.startsWith('group:'))return showGroup(k.slice(6));open(k,n.querySelector('.tl,.cv'))}
function itemMenu(k,n){const r=box(n.querySelector('.tl,.cv')||n),[l,i]=spot(k),it=l[i];
 if(it.t==='clock')return menu([['x','Remove from Home',()=>take(k)]],r);
 if(it.t==='group')return menu([['pencil','Rename',()=>askName('Rename group',it.name,'Rename',v=>{it.name=v;drawHome()})],['layout-grid','Ungroup',()=>{const g=it.items;l.splice(i,1,...g);drawHome()}]],r);
 if(it.t==='app')return menu([['external-link','Open',()=>open(k,n.querySelector('.tl'))],['x','Remove from Home',()=>take(k)]],r);
 wsMenu(it.id,r,it)}
function wsMenu(id,r,it){const w=ws(id),t=tasks.find(t=>t.ws===id);menu([['external-link',t?'Show':'Open',()=>open('ws:'+id)],['hammer','Edit in the Builder',()=>edit(id)],['timer','Focus',()=>focusSheet(id)],
 ...(it?[[it.big?'grid':'square',it.big?'Make small':'Make large',()=>{it.big=it.big?0:1;const s=spot('ws:'+id);if(s[0]===D.dock||s[2]){s[0].splice(s[1],1);it.big=1;D.home[page].push(it)}drawHome()}]]:[]),
 ...(t?[['square','Stop',()=>{if(t===at)A.wstop(id);else stop(t);toast(w.name+' stopped')}]]:[]),
 ...(it?[['x','Remove from Home',()=>take('ws:'+id)]]:[['house','Add to Home',()=>{if(spot('ws:'+id))toast('It\u2019s on Home already');else{D.home[page].push({t:'ws',id});drawHome();toast('Added to Home')}}]]),
 ['trash','Move to Trash',()=>binWs(id),'bad']],r)}
function take(k){const s=spot(k);if(!s)return;const [x]=s[0].splice(s[1],1);drawHome();toast('Removed from Home',()=>{s[0].splice(s[1],0,x);if(!D.home.includes(s[0])&&s[0]!==D.dock&&!s[2])D.home[0].push(x);drawHome()})}
function binWs(id){const w=ws(id),was=JSON.stringify([D.home,D.dock]),t=tasks.find(t=>t.ws===id);if(t)stop(t);w.trash=Date.now();drawHome();refresh();toast(w.name+' is in the Trash',()=>{w.trash=0;[D.home,D.dock]=JSON.parse(was);drawHome();refresh()})}
function refresh(){['files','builder','settings'].forEach(draw);if(drawerOpen)drawDrawer()}
{const root=$('#home');let sx=0;
root.addEventListener('pointerdown',e=>{if(e.target.closest('#nav')||at!==HOME||HOME.s.app||ov.on)return;const a=pt(e),n=e.target.closest('.it');let ax=null,l=a,t0=performance.now(),vx=0,vy=0,tm,id=e.pointerId,menuOn=false;
 if(n){tm=setTimeout(()=>{buzz();menuOn=true;n.style.transition='transform .2s';n.style.transform='scale(1.06)';itemMenu(n.dataset.k,n)},e.button===2?0:400)}
 else tm=setTimeout(()=>{ax='done';buzz();menu([['image','Wallpaper',()=>{const t=open('app:settings');t.s.sub='wall';t.draw()}],['plus','New wadspace',newWs],['layers','All wadspaces',openDrawer]],{x:a.x-10,y:a.y-10,w:20,h:20})},450);
 const mv=e=>{if(e.pointerId!==id)return;const p=pt(e),dx=p.x-a.x,dy=p.y-a.y,n0=performance.now(),d=Math.max(1,n0-t0);vx=.6*vx+.4*(p.x-l.x)/d;vy=.6*vy+.4*(p.y-l.y)/d;l=p;t0=n0;
  if(held){moveHeld(p);return}if(ax==='done')return;
  if(menuOn){if(Math.hypot(dx,dy)>10){closeMenu();lift(n,a,p);moveHeld(p)}return}
  if(!ax){if(Math.hypot(dx,dy)<9)return;clearTimeout(tm);ax=Math.abs(dx)>Math.abs(dy)?'x':dy<0?'up':'down'}
  if(ax==='x'){const E=(page===0&&dx>0)||(page===D.home.length-1&&dx<0);$('#pages').classList.remove('an');$('#pages').style.transform=`translate3d(${-page*W()+(E?dx*.3:dx)}px,0,0)`}
  if(ax==='up')pullDrawer(dy);if(ax==='down')pullShade(dy)};
 const up=e=>{if(e.pointerId!==id)return;clearTimeout(tm);removeEventListener('pointermove',mv);removeEventListener('pointerup',up);removeEventListener('pointercancel',up);
  if(n){n.style.transform=''}
  if(held){drop();quiet=Date.now();return}if(menuOn||ax==='done'){heldAt=Date.now();return}
  const dx=l.x-a.x,dy=l.y-a.y;if(!ax){if(n&&!e.button&&e.type==='pointerup'){heldAt=Date.now();tapItem(n.dataset.k,n)}return}
  if(performance.now()-t0>90)vx=vy=0;
  if(ax==='x')setPage(page+(dx<-W()*.3||vx<-.3?1:dx>W()*.3||vx>.3?-1:0));
  if(ax==='up')dy<-110||vy<-.4?openDrawer():closeDrawer();if(ax==='down')dy>90||vy>.4?openShade():closeShade()};
 addEventListener('pointermove',mv);addEventListener('pointerup',up);addEventListener('pointercancel',up)});
root.addEventListener('keydown',e=>{const n=e.target.closest('.it');if(n&&(e.key==='Enter'||e.key===' ')){e.preventDefault();tapItem(n.dataset.k,n)}})}
function lift(n,a,p,group){const k=n.dataset.k,r=box(n);if(group){$('#grp')?.remove();closeSheet()}
 const [l,i]=spot(k),it=l[i],g=el('<div id="ghost"></div>');g.style.width=r.w+'px';g.style.height=r.h+'px';const c=n.cloneNode(true);c.style.transform='';g.append(c);phone.append(g);
 held={it,k,g,ox:a.x-r.x,oy:a.y-r.y,from:JSON.stringify([D.home,D.dock]),aim:null,t:0};if(group){l.splice(i,1);D.home[page].push(it)}
 if(!D.home[D.home.length-1].length===false)D.home.push([]);drawHome();
 if(it.t==='ws'||it.t==='group')phone.append(el(`<div class="lay" id="zones">${it.t==='ws'?`<div data-z="edit">${ic('hammer',20)}Edit</div><div data-z="bin" class="bad">${ic('trash',20)}Trash</div>`:`<div data-z="off">${ic('x',20)}Ungroup</div>`}</div>`));else phone.append(el(`<div class="lay" id="zones"><div data-z="off">${ic('x',20)}Remove from Home</div></div>`));
 markHeld()}
const markHeld=()=>{$$('.it').forEach(n=>n.classList.toggle('held',!!held&&n.dataset.k===held.k&&!n.closest('#ghost')))};
function flip(f){const b=new Map($$('#pages .it,#dock .it').map(n=>[n.dataset.k,box(n)]));f();markHeld();$$('#pages .it,#dock .it').forEach(n=>{const o=b.get(n.dataset.k),r=box(n);if(o&&(Math.abs(o.x-r.x)>1||Math.abs(o.y-r.y)>1)&&!matchMedia('(prefers-reduced-motion:reduce)').matches)n.animate([{transform:`translate(${o.x-r.x}px,${o.y-r.y}px)`},{transform:'none'}],{duration:260,easing:'cubic-bezier(.2,.85,.25,1)'})})}
function moveHeld(p){const h=held;h.g.style.transform=`translate3d(${p.x-h.ox}px,${p.y-h.oy}px,0) scale(1.07)`;h.p=p;
 let z=null;$$('#zones div').forEach(n=>{const r=box(n),on=p.x>r.x&&p.x<r.x+r.w&&p.y<r.y+r.h;n.classList.toggle('hot',on);if(on)z=n.dataset.z});h.z=z;if(z){aim(null);return}
 /* the edge of the screen: the next page */
 const e=p.x<16?-1:p.x>W()-16?1:0;if(e!==h.e){clearTimeout(h.et);h.e=e;if(e)h.et=setTimeout(()=>{if(held===h&&D.home[page+e]){setPage(page+e);h.e=0;buzz()}},480)}if(e)return;
 const dock=p.y>box($('#dock')).y-4,list=dock?D.dock:D.home[page],cont=dock?$('#dock'):$$('.pg')[page];
 if(dock&&(h.it.big||h.it.t==='clock'?h.it.t==='clock':false))return;
 let best=null;for(const n of cont.children){if(n.dataset.k===h.k)continue;const r=box(n),cx=r.x+r.w/2,cy=r.y+r.h/2,d=Math.hypot((p.x-cx)/r.w,(p.y-cy)/r.h);if(!best||d<best.d)best={n,d,r,cx,cy}}
 const inMid=best&&Math.abs(p.x-best.cx)<best.r.w*.24&&Math.abs(p.y-best.cy)<best.r.h*.26,bk=best?.n.dataset.k;
 if(inMid&&h.it.t!=='clock'&&h.it.t!=='group'&&bk!=='clock'&&!dock){aim(best.n);return}aim(null);
 clearTimeout(h.lt);if(performance.now()-h.t<170){h.lt=setTimeout(()=>{if(held===h)moveHeld(h.p)},180);return}
 const src=spot(h.k);let to=list.length;
 if(best&&best.d<1.3){const others=list.filter(x=>x!==h.it);to=others.findIndex(x=>kOf(x)===bk)+(p.y>best.r.y+best.r.h?1:p.y<best.r.y?0:p.x>best.cx?1:0)}else to=list.filter(x=>x!==h.it).length;
 if(src[0]===list&&src[1]===to)return;if(dock&&src[0]!==list&&list.length>=5)return;
 h.t=performance.now();flip(()=>{src[0].splice(src[1],1);list.splice(to,0,h.it);const pg=page;drawHome();page=pg;setPage(pg,false)})}
function aim(n){if(held.aim===n)return;held.aim?.classList.remove('aim');held.aim=n;if(n){n.classList.add('aim');buzz()}}
function drop(){const h=held;h.t=0;if(h.p&&!h.z&&!h.aim)moveHeld(h.p);clearTimeout(h.et);clearTimeout(h.lt);const was=h.from;$('#zones')?.remove();held=null;const back=()=>{[D.home,D.dock]=JSON.parse(was);drawHome()};
 if(h.z==='edit'){h.g.remove();back();edit(h.it.id);return}
 if(h.z==='bin'){h.g.remove();back();binWs(h.it.id);return}
 if(h.z==='off'){h.g.remove();back();if(h.it.t==='group'){const s=spot(h.k);s[0].splice(s[1],1,...s[0][s[1]].items);drawHome()}else take(h.k);return}
 if(h.aim){const tk=h.aim.dataset.k,s=spot(h.k);s[0].splice(s[1],1);const [l,i]=spot(tk);h.g.remove();
  if(l[i].t==='group')l[i].items.push(h.it);else{const o=l[i],tag=(ws(h.it.id)?.tag&&ws(h.it.id).tag===ws(o.id)?.tag)?ws(o.id).tag:'Group';l[i]={t:'group',id:uid(),name:tag,items:[o,h.it]}}
  drawHome();return}
 drawHome();const n=$$(`[data-k="${h.k}"]`).find(n=>!n.closest('#ghost'));if(n){const r=box(n);n.classList.add('held');h.g.style.transition='transform .25s cubic-bezier(.2,.85,.25,1)';h.g.style.transform=`translate3d(${r.x+(r.w-h.g.offsetWidth)/2}px,${r.y+(r.h-h.g.offsetHeight)/2}px,0)`;setTimeout(()=>{h.g.remove();n.classList.remove('held')},240)}else h.g.remove()}
function showGroup(id){const g=spot('group:'+id);if(!g)return;const it=g[0][g[1]];sheet(`<div style="display:flex;align-items:center"><h2 style="flex:1">${esc(it.name)}</h2><button class="ib" data-a="grename:${id}" aria-label="Rename">${ic('pencil',20)}</button></div><div class="four" id="grp" style="padding:14px 0 4px">${it.items.map(x=>itemHtml({...x,big:0})).join('')}</div><p>Drag one out to put it back on Home.</p>`);
 $$('#grp .it').forEach(n=>{n.style.minHeight='92px';n.addEventListener('pointerdown',e=>{const a=pt(e);let go=false,on=true;const t=setTimeout(()=>{go=true;buzz()},260),mv=e=>{const p=pt(e);if(held){moveHeld(p);return}if(Math.hypot(p.x-a.x,p.y-a.y)>12){clearTimeout(t);lift(n,a,p,true);moveHeld(p)}},up=()=>{on=false;clearTimeout(t);removeEventListener('pointermove',mv);removeEventListener('pointerup',up);if(held){drop();quiet=Date.now()}else{heldAt=Date.now();open(n.dataset.k,n.querySelector('.tl'))}};addEventListener('pointermove',mv);addEventListener('pointerup',up)})})}
A.grename=id=>{const g=spot('group:'+id),it=g[0][g[1]];askName('Rename group',it.name,'Rename',v=>{it.name=v;drawHome()})};

/* ---------- all wadspaces: up from Home ---------- */
let drawerOpen=false,tag='All',q='';const drawer=$('#drawer');
const tags=()=>[...new Set(live().map(w=>w.tag).filter(Boolean))];
function drawDrawer(){const f=s=>s.toLowerCase().includes(q.toLowerCase());if(tag!=='All'&&!tags().includes(tag))tag='All';
 const L=live().filter(w=>(tag==='All'||w.tag===tag)&&(f(w.name)||w.apps.some(a=>f(APPS[a].name)))),P=Object.keys(SYS).filter(k=>f(SYS[k][0])),F=q?D.files.filter(x=>!x.trash&&x.kind!=='dir'&&f(x.name)).slice(0,5):[];
 $('#dchips').innerHTML=['All',...tags()].map(t=>`<button class="chip ${t===tag?'on':''}" data-a="tag:${esc(t)}">${esc(t)}</button>`).join('');$('#dchips').hidden=!!q;
 $('#dlist').innerHTML=`${L.length?`<div class="covers">${L.map(w=>`<button data-a="open:ws:${w.id}" data-h="wsm:${w.id}">${cover(w)}</button>`).join('')}</div>`:''}
 ${q?'':`<button class="row" data-a="newws" style="margin-top:8px"><span class="ico">${ic('plus')}</span><div><b>New wadspace</b></div></button>`}
 ${P.length&&(tag==='All'||q)?`<h3>The phone</h3><div class="four">${P.map(k=>`<button class="it" data-a="open:app:${k}">${sysTile(k)}<span class="lb">${SYS[k][0]}</span></button>`).join('')}</div>`:''}
 ${F.length?`<h3>Files</h3>${F.map(x=>`<button class="row" data-a="openfile:${x.id}"><span class="ico">${fileIcon(x)}</span><div><b class="el">${esc(x.name)}</b></div></button>`).join('')}`:''}
 ${L.length+P.length+F.length?'':`<div class="mt">${ic('search',40)}Nothing called \u201c${esc(q)}\u201d</div>`}`}
function pullDrawer(dy){if(!drawerOpen&&drawer.style.visibility!=='visible'){q='';$('#dq').value='';drawDrawer()}drawer.classList.remove('an');drawer.style.visibility='visible';drawer.style.transform=`translateY(${clamp(HH()+dy*1.6,0,HH())}px)`}
function openDrawer(){if(!drawerOpen){q='';$('#dq').value='';drawDrawer();$('#dlist').scrollTop=0}drawerOpen=true;drawer.classList.add('an');drawer.style.visibility='visible';drawer.style.transform='none';$('#dlist').onscroll=ta;ta();who()}
function closeDrawer(){if(drawer.style.visibility!=='visible')return;drawerOpen=false;hideKbd();drawer.classList.add('an');drawer.style.transform='';setTimeout(()=>{if(!drawerOpen)drawer.style.visibility=''},380);who()}
A.tag=t=>{tag=t;drawDrawer()};A.wsm=(id,t,n)=>wsMenu(id,box(n));A.newws=()=>newWs();
$('#dq').addEventListener('input',e=>{q=e.target.value;drawDrawer()});
A.dgo=()=>{const n=$('#dlist [data-a^="open"]');if(q&&n)n.click()};
{let on,top;drag(drawer,(p,e)=>{on=null;top=$('#dlist').scrollTop<=0||!e.target.closest('#dlist')},(dx,dy)=>{if(on===null&&Math.hypot(dx,dy)>10)on=top&&dy>Math.abs(dx);if(on){drawer.classList.remove('an');drawer.style.transform=`translateY(${Math.max(0,dy)}px)`}},(dx,dy,v)=>{if(!on)return;quiet=Date.now();dy>120||v.y>.5?closeDrawer():openDrawer()})}

/* ---------- pulled down from the top ---------- */
let shadeOpen=false;const shade=$('#shade');
const TILES=[['wifi','wifi','Wi-Fi',()=>D.q.wifi?'Harbour Row':'Off'],['bt','bluetooth','Bluetooth',()=>D.q.bt?'On':'Off'],['focus','timer','Focus',()=>focusEnd?left()+' left':'Off'],['dnd','ban','Quiet',()=>D.q.dnd?'Calls only':'Off'],['torch','torch','Flashlight',()=>D.q.torch?'On':'Off'],['save','leaf','Battery saver',()=>D.q.save?'On':'Off']];
const noteHtml=(n,lock)=>`<div class="nt" data-a="note:${n.id}" data-n="${n.id}" role="button" tabindex="0">${n.ws&&ws(n.ws)?wsTile(ws(n.ws)):sysTile(n.sys||'settings').replace('28','20').replace('28','20')}<div><small>${n.ws&&ws(n.ws)?esc(ws(n.ws).name)+' \u00b7 ':''}${n.app}</small><b>${esc(n.title)}</b><p>${lock==='hide'?'':esc(n.text)}</p></div></div>`;
let song={id:'m1',on:false,at:62};
const playHtml=()=>song.on||song.used?`<div class="play" style="${wall(file(song.id)?.body||'tide')}"><div><b style="font-weight:600">${esc((file(song.id)?.name||'').replace('.mp3',''))}</b><br><small>Listen \u00b7 Music</small></div><button class="ib" data-a="play" aria-label="${song.on?'Pause':'Play'}">${ic(song.on?'pause':'play')}</button><button class="ib" data-a="next" aria-label="Next">${ic('next')}</button></div>`:'';
function drawShade(){const y=$('#shade .sc')?.scrollTop||0;shade.innerHTML=`<div class="top"><div><h1>${hm()}</h1><p>${dt()}</p></div><button class="ib" data-a="qset" aria-label="Settings">${ic('settings')}</button><button class="ib" data-a="power" aria-label="Power">${ic('power')}</button></div>
 <div class="sc"><div class="qs">${TILES.map(t=>`<button class="${(t[0]==='focus'?focusEnd:D.q[t[0]])?'on':''}" data-a="q:${t[0]}">${ic(t[1])}<span><b>${t[2]}</b><small>${t[3]()}</small></span></button>`).join('')}</div>
 ${[['bri','sun','Brightness'],['vol','volume-2','Sound']].map(s=>`<div class="sl" data-s="${s[0]}" role="slider" aria-label="${s[2]}" aria-valuenow="${D.q[s[0]]}"><i style="width:${D.q[s[0]]}%"></i>${ic(s[1])}</div>`).join('')}
 ${playHtml()}${D.notes.length?`<h3 style="display:flex;justify-content:space-between;align-items:center">Notifications<button data-a="nclear" class="chip" style="height:32px;color:var(--fg)">Clear all</button></h3>${D.notes.map(n=>noteHtml(n)).join('')}`:'<h3 style="text-align:center;margin-top:34px">No notifications</h3>'}</div>`;const c=$('#shade .sc');c.scrollTop=y;c.onscroll=ta;ta();who()}
/* at the end of the list a swipe up closes it; at the start of all wadspaces a swipe down does */
function ta(){const c=$('#shade .sc');if(c)c.style.touchAction=c.scrollHeight<=c.clientHeight+2?'none':c.scrollTop+c.clientHeight>=c.scrollHeight-2?'pan-up':'pan-y';const d=$('#dlist');d.style.touchAction=d.scrollHeight<=d.clientHeight+2?'none':d.scrollTop<1?'pan-down':'pan-y'}
function pullShade(dy){if(shade.style.visibility!=='visible')drawShade();shade.classList.remove('an');shade.style.visibility='visible';shade.style.transform=`translateY(${clamp(-HH()+dy*1.8,-HH(),0)}px)`}
function openShade(){hideKbd();if(!shadeOpen)drawShade();shadeOpen=true;shade.classList.add('an');shade.style.visibility='visible';shade.style.transform='none';who()}
function closeShade(){if(shade.style.visibility!=='visible')return;shadeOpen=false;shade.classList.add('an');shade.style.transform='';setTimeout(()=>{if(!shadeOpen)shade.style.visibility=''},380);who()}
shade.style.visibility='';
{let m;drag($('#status'),()=>{m=false;if(lockOn&&$('#pin').classList.contains('on'))return false},(dx,dy)=>{if(dy>6)m=true;if(m)pullShade(dy)},(dx,dy,v)=>{if(!m)return;quiet=Date.now();dy>80||v.y>.35?openShade():closeShade()})}
{let on,sl,nt;const set=(s,p)=>{const r=box(s),k=s.dataset.s;D.q[k]=Math.round(clamp((p.x-r.x)/r.w,.03,1)*100);s.firstElementChild.style.width=D.q[k]+'%';if(k==='bri')$('#bri').style.opacity=(1-D.q.bri/100)*.75;save()};
 drag(shade,(p,e)=>{on=null;nt=e.target.closest('.nt');sl=e.target.closest('.sl');if(sl)set(sl,p);if(!e.target.closest('.sc')||$('#shade .sc').scrollTop+$('#shade .sc').clientHeight>=$('#shade .sc').scrollHeight-2)on='can'},
 (dx,dy,p)=>{if(sl)return set(sl,p);if(nt&&(nt.mv||Math.abs(dx)>12&&Math.abs(dx)>Math.abs(dy)*1.5)){nt.mv=1;nt.style.transform=`translateX(${dx}px)`;nt.style.opacity=1-Math.abs(dx)/320;return}if((on==='can'||on===1)&&dy<-12){on=1;shade.classList.remove('an');shade.style.transform=`translateY(${dy}px)`}},
 (dx,dy,v)=>{if(sl)return;if(nt?.mv){quiet=Date.now();nt.mv=0;if(Math.abs(dx)>110||Math.abs(v.x)>.6){const n=D.notes.find(n=>n.id===nt.dataset.n);D.notes=D.notes.filter(x=>x!==n);save();drawShade()}else{nt.style.cssText=''}return}if(on===1){quiet=Date.now();dy<-90||v.y<-.4?closeShade():openShade()}})}
A.q=k=>{if(k==='focus'){closeShade();const t=at;if(focusEnd)A.focusinfo();else if(t?.ws)focusSheet(t.ws);else choose('Focus on which wadspace?',live().map(w=>({name:w.name,pic:wsTile(w),v:w.id})),id=>focusSheet(id));return}D.q[k]=!D.q[k];save();drawShade();draw('settings')};
A.nclear=()=>{D.notes=[];save();drawShade()};A.qset=()=>open('app:settings');
A.note=id=>{const n=D.notes.find(n=>n.id===id);if(lockOn){showPin(()=>A.note(id));return}if(focusEnd&&n.go!==focusKey){toast('Focus is on. Calls still come through.');return}D.notes=D.notes.filter(x=>x!==n);save();open(n.go);if(n.id==='n1'){const t=tasks.find(t=>t.sys==='files');t.s={tab:'files',dir:'down'};t.draw()}};
A.power=()=>choose('Power',[{name:'Lock',icon:'lock',v:'lock'},{name:'Restart',icon:'rotate-ccw',note:'Open wadspaces are stopped first',v:'re'},{name:'Turn off',icon:'power',v:'off'},{name:'Emergency call',icon:'phone',v:'sos'}],v=>{closeShade();if(v==='lock')sleep();if(v==='off'||v==='re'){stopAll();sleep();toast('')
 ;$('#toast').classList.remove('on');if(v==='re')setTimeout(wake,1500)}if(v==='sos')open('app:phone')});

/* ---------- lock ---------- */
let lockOn=true,asleep=false,pin='',pinDo=null;
function drawLock(){$('#lock').innerHTML=`<div class="wall" style="${wall(D.lockwall)}"></div><div class="clk"><b>${hm().replace(':','<br>')}</b><span>${dt()}</span></div><div class="ns">${playHtml()}${D.notes.slice(0,3).map(n=>noteHtml(n)).join('')}</div>
 <div class="ft"><button data-a="torch" class="${D.q.torch?'on':''}" aria-label="Flashlight">${ic('torch')}</button><span>Swipe up to unlock</span><button data-a="lockcam" aria-label="Camera">${ic('camera')}</button></div>
 <div id="pin"><h2>Enter your PIN</h2><div class="dd"></div><p style="color:var(--mut);margin-top:-12px">Any four digits work here</p><div class="pad">${[1,2,3,4,5,6,7,8,9].map(n=>`<button data-p1="${n}">${n}</button>`).join('')}<button class="no" data-a="open:app:phone">SOS</button><button data-p1="0">0</button><button class="no" data-p1="x" aria-label="Delete">${ic('delete')}</button></div></div>`;dd()}
const dd=()=>$('#pin .dd').innerHTML=[0,1,2,3].map(i=>`<i class="${i<pin.length?'on':''}"></i>`).join('');
function showPin(f){pinDo=f||null;pin='';dd();$('#pin').classList.add('on')}
A.pin=n=>{pin=n==='x'?pin.slice(0,-1):(pin+n).slice(0,4);dd();buzz();if(pin.length===4)setTimeout(unlock,140)};
phone.addEventListener('pointerdown',e=>{const b=e.target.closest('[data-p1]');if(b){ate=true;A.pin(b.dataset.p1)}});
function lock(){lockOn=true;pin='';hideKbd();closeMenu();closeSheet();closeShade();closeDrawer();const l=$('#lock');l.hidden=false;l.style.cssText='';drawLock();who();hush()}
function unlock(){lockOn=false;const l=$('#lock');l.style.opacity=0;l.style.transform='scale(1.08)';setTimeout(()=>{if(!lockOn)l.hidden=true},300);who();const f=pinDo;pinDo=null;f?.();hush()}
function sleep(){asleep=true;lock();$('#off').hidden=false}function wake(){asleep=false;$('#off').hidden=true;drawLock();who()}
$('#off').onclick=wake;$('#pw').onclick=()=>asleep?wake():sleep();
const vol=d=>{if(asleep)return;D.q.vol=clamp(D.q.vol+d,0,100);save();toast('Sound '+D.q.vol+' %');if(shadeOpen)drawShade()};$('#vu').onclick=()=>vol(10);$('#vd').onclick=()=>vol(-10);
A.torch=()=>{D.q.torch=!D.q.torch;drawLock();who();save()};A.lockcam=()=>showPin(()=>open('app:camera'));
drag($('#lock'),(p,e)=>{if($('#pin').classList.contains('on'))return $('#pin').classList.contains('on')&&p.y<400?undefined:false},(dx,dy)=>{if(!$('#pin').classList.contains('on')&&dy<0)$('#lock .clk').style.transform=`translateY(${dy*.35}px)`},(dx,dy,v)=>{$('#lock .clk').style.transform='';if($('#pin').classList.contains('on')){if(dy>80)$('#pin').classList.remove('on');return}if(dy<-60||v.y<-.4){quiet=Date.now();showPin()}});

/* ---------- focus ---------- */
let focusEnd=0;const left=()=>{const m=Math.max(1,Math.ceil((focusEnd-Date.now())/6e4));return m+' min'};
function focusSheet(id){let m=25;const w=ws(id),d=()=>{$('#sheet').innerHTML=`<h2>Focus on ${esc(w.name)}</h2><p>You stay in it until the time is up. Calls still come through.</p><div class="wrap" style="margin:18px 0 0">${[15,25,50,90].map(x=>`<button class="chip ${x===m?'on':''}" data-a="fmin:${x}" style="flex:1;justify-content:center">${x} min</button>`).join('')}</div><div class="bt"><button class="btn" data-a="close">Cancel</button><button class="btn go" data-a="fgo">Start</button></div>`};
 sheet('');d();A.fmin=x=>{m=+x;d()};A.fgo=()=>{closeSheet();open('ws:'+id);startFocus(m)}}
function startFocus(m){focusKey=at.key;if(ov.on)closeOv();focusEnd=Date.now()+m*6e4;who();hush()}
A.focusinfo=()=>sheet(`<h2>${left()} left</h2><p>On a real phone there is no button here. This one is for trying the spike.</p><div class="bt"><button class="btn" data-a="close">Keep going</button><button class="btn go" data-a="fend">End focus</button></div>`);
A.fend=()=>{focusEnd=0;closeSheet();who();hush()};

/* ---------- a call ---------- */
let callOn=false,callT;
function ring(name='Mina',out){callOn=true;hideKbd();if(asleep)wake();const c=$('#call');c.hidden=false;let s=0;const d=(up)=>{c.innerHTML=`<div class="wall" style="${wall(D.lockwall)}"></div><div class="c"><span class="av" style="width:104px;height:104px;font-size:40px">${esc(name[0])}</span><h1>${esc(name)}</h1><p>${up?Math.floor(s/60)+':'+String(s%60).padStart(2,'0'):out?'Calling\u2026':'555 0142, mobile'}</p><div class="row" style="cursor:auto">${up||out?`<button class="cb" data-a="noop" aria-label="Mute">${ic('mic')}</button><button class="cb n" data-a="hang" aria-label="Hang up">${ic('phone-off',28)}</button><button class="cb" data-a="noop" aria-label="Speaker">${ic('volume-2')}</button>`:`<button class="cb n" data-a="hang" aria-label="Decline">${ic('phone-off',28)}</button><button class="cb y" data-a="answer" aria-label="Answer">${ic('phone',28)}</button>`}</div></div>`};
 d(false);clearInterval(callT);A.answer=()=>{callT=setInterval(()=>{s++;const p=$('#call p');if(p)p.textContent=Math.floor(s/60)+':'+String(s%60).padStart(2,'0')},1000);d(true)};if(out)setTimeout(()=>callOn&&A.answer(),1800)}
A.hang=()=>{callOn=false;clearInterval(callT);$('#call').hidden=true};A.noop=(x,t,n)=>{n.style.background=n.style.background?'':'#fff';n.style.color=n.style.color?'':'#0a0614'};

/* ---------- about a wadspace: what it is and what it may reach ---------- */
const CAN=[['net','globe','Internet'],['camera','camera','Camera'],['mic','mic','Microphone'],['place','map-pin','Location']];
const reach=w=>`<div class="box">${CAN.map(c=>`<button class="row ${w.can[c[0]]?'on':''}" data-a="can:${w.id}/${c[0]}"><span class="ico">${ic(c[1])}</span><div><b>${c[2]}</b></div><span class="sw"></span></button>`).join('')}</div>`;
function about(id){const w=ws(id),t=tasks.find(t=>t.ws===id);if(ov.on&&ov.t.ws!==id)closeOv();sheet(`<div style="display:flex;gap:14px;align-items:center">${wsTile(w)}<div><h2>${esc(w.name)}</h2><p style="margin:2px 0 0">Its own files and sign-ins, apart from the rest</p></div></div>
 <div style="display:flex;justify-content:space-around;margin:18px 0 0">${[['house','Its home','whome'],['timer','Focus','wfocus'],['hammer','Edit','wedit'],['square','Stop','wstop']].map(b=>`<button class="rd" data-a="${b[2]}:${id}"><span>${ic(b[0],20)}</span>${b[1]}</button>`).join('')}</div>
 <div class="sc"><h3>It may use</h3><div class="box" style="background:var(--bg)">${reach(w).replace('<div class="box">','')}<h3>Phone folders it can open</h3><div class="wrap">${w.folders.map(f=>file(f)?`<span class="chip" style="background:var(--bg)">${ic('folder',16)}${esc(file(f).name)}</span>`:'').join('')||'<span style="color:var(--mut)">None</span>'}</div></div>`)}
A.about=id=>about(id);A.can=s=>{const [id,k]=s.split('/'),w=ws(id);w.can[k]=!w.can[k];save();if($('#sheet').classList.contains('on')){const y=$('#sheet .sc').scrollTop;about(id);$('#sheet .sc').scrollTop=y}draw('builder')};
A.whome=id=>{closeSheet();const t=tasks.find(t=>t.ws===id);if(t===at)innerHome(t);else{t.s.app=null;itrack(t)}};A.wfocus=id=>focusSheet(id);A.wedit=id=>edit(id);A.wstop=id=>{closeSheet();if(focusEnd){toast('Focus is on. Calls still come through.');return}closeOv();const t=tasks.find(t=>t.ws===id);goHome();setTimeout(()=>stop(t),420)};
