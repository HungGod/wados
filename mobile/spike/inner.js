/* ---------- inside a space, Home or a wadspace ----------
   Its home screen is stop 0 and its open apps follow. ov is its switcher: f 0 shows them as cards under a bar of
   the open spaces, f 1 is that bar pulled down to a full page, with the open apps as icons at the bottom, and f -1 is it pushed up
   out of the way, which is remembered (D.o.hid). */
const base=()=>D.o.hid?-1:0;
const mix=(a,b,f)=>a+(b-a)*f;
const lay=(t,a)=>t.el.querySelector(`:scope>[data-w="${a}"]`);
const icur=t=>t.s.ran.indexOf(t.s.app)+1;
function paintWs(t,only){const w=ws(t.ws),s=t.s,n0=s.ran.length;s.ran=s.ran.filter(a=>w.apps.includes(a)||a==='terminal');if(!s.ran.includes(s.app))s.app=null;
 const put=(a,c,html)=>{let n=lay(t,a);if(n&&only&&only!==a)return;if(!n){n=el(`<div class="${c}" data-w="${a}"></div>`);n.style.visibility=a==='home'?'':'hidden';t.el.append(n)}fill(n,html)};
 put('home','whm',wsHome(w));s.ran.forEach(a=>put(a,'win',`<div class="app">${(IN[a]||IN.other)(t,w,a)}</div>`));
 $$(':scope>.win',t.el).forEach(n=>{if(!s.ran.includes(n.dataset.w))n.remove()});if(s.ran.length<n0){itrack(t);if(ov.on&&ov.t===t)drawOv()}}
const wsHome=w=>`<div class="wall" style="${wall(w.wall)}"></div><div class="app" style="background:linear-gradient(rgb(8 4 16/.35),transparent 40%)"><div class="wh"><h1>${esc(w.name)}</h1><div class="four">${[...w.apps,'terminal'].map(x=>`<button class="it" data-a="app:${x}"><span class="tl" style="background:rgb(14 9 25/.82)">${appIcon(x,34)}</span><span class="lb">${APPS[x].name}</span></button>`).join('')}${w.apps.includes('browser')?w.sites.map(x=>`<button class="it" data-a="site:${x}"><span class="tl" style="background:rgb(14 9 25/.82)">${siteIcon(x,32)}</span><span class="lb">${SITES[x][0]}</span></button>`).join(''):''}</div></div></div>`;
const OV=()=>{const h=HH(),u=clamp(-ov.f,0,1),y1=mix(178,102,u);return{y1,k:mix(clamp((h-278)/h,.4,.66),clamp((h-202)/h,.4,.75),u)}};
function itrack(t,{x=0,y=0,anim=false}={}){const s=t.s,L=s.ran.map(a=>lay(t,a)),c=icur(t),h=lay(t,'home'),w=W()+16,on=ov.on&&ov.t===t;if(!h)return;
 phone.classList.toggle('an',anim);t.el.classList.toggle('ovr',on);h.style.visibility='visible';let d=0;
 if(on){const f=Math.max(0,ov.f),u=Math.max(0,-ov.f),m=OV(),k=m.k,st=W()*k+18,i0=Math.round(ov.pos),lb=$$('#ov .lab'),top=mix(m.y1,HH()+60,f),fade=clamp(1-f*1.7,0,1);
  [h,...L].forEach((n,i)=>{const o=i-ov.pos,v=i===i0?(i?y:y*.16):0;n.style.opacity=fade;n.style.visibility=Math.abs(o)<2.6&&f<1?'visible':'hidden';setT({el:n},o*st+x,top-(HH()-HH()*k)/2+v,k,24);
   if(lb[i]){lb[i].style.transform=`translate3d(${o*st+x}px,${top-38+v}px,0)`;lb[i].style.width=W()*k+'px';lb[i].style.marginLeft=-W()*k/2+'px';lb[i].style.opacity=i&&v?clamp(1+v/200,0,1):fade}});
  $('#ov .pn').style.height=(u?mix(134,60,u):mix(134,HH()-128,f))+'px';$('#ov .pn').style.setProperty('--u',u);
  $('#ov .qb').style.cssText=`opacity:${clamp(1-f*2.6-u*1.7,0,1)};visibility:${f>.4||u>.6?'hidden':'inherit'}`;$('#ov .fl').style.opacity=clamp(f*2-.7,0,1);$('#ov .fl').style.visibility=f<.35?'hidden':'inherit';
  const g=$('#ov footer'),b=$('#ov .ais');g.style.opacity=clamp(1-f*3,0,1);g.style.visibility=f>.33?'hidden':'inherit';b.style.opacity=clamp(f*2-1,0,1);b.style.transform=`translateY(${(1-f)*-60}px)`;b.style.visibility=f<.5?'hidden':'inherit'}
 else if(y<0&&c){const p=clamp(-y/HH(),0,1),k=1-p*.62;h.style.opacity=1;setT({el:h},0,0,.94+p*.06,0);d=clamp(1-p*1.6,0,1)*.9;
  L.forEach((n,i)=>{const o=i+1-c;n.style.opacity=1;n.style.visibility=Math.abs(o)<2?'visible':'hidden';setT({el:n},o*(W()*k+18)+x*.7,y*.42,k,42)})}
 else{const R=x||moving?(real.matches?18:42):0;h.style.opacity=1;if(y<0)setT({el:h},0,y*.25,1-clamp(-y/HH(),0,1)*.5,30);else setT({el:h},-c*w+x,0,1,R);
  L.forEach((n,i)=>{const o=i+1-c;n.style.opacity=1;n.style.visibility=Math.abs(o)<2?'visible':'hidden';setT({el:n},o*w+x,0,1,R)})}
 h.style.setProperty('--d',d);who()}
function ovOff(){if(!ov.on)return null;const t=ov.t;ov.on=false;ov.f=0;$('#ov').classList.remove('on','full');t.el.classList.remove('ovr');return t}
function closeOv(){const t=ovOff();if(t)itrack(t,{anim:true});hush()}
function goInner(t,i){ovOff();hideKbd();t.s.app=i?t.s.ran[clamp(i,1,t.s.ran.length)-1]:null;itrack(t,{anim:true});hush()}
/* the open app shrinks into its icon on the wadspace's home */
function innerHome(t){const a=t.s.app,n=a&&lay(t,a),h=lay(t,'home'),wasOv=ov.on;ovOff();hideKbd();t.s.app=null;if(!n||wasOv){itrack(t,{anim:true});hush();return}
 const was=h.style.transform;h.style.transition='none';h.style.transform='none';h.style.borderRadius=0;h.style.opacity=1;const g=h.querySelector(`[data-a="app:${a}"] .tl`),r=t.home?tileOf('app:'+a)||{x:W()/2-29,y:HH()/2,w:58,h:58}:g?box(g):{x:W()/2-29,y:HH()/2,w:58,h:58},k=r.w/W();h.style.transform=was.includes('translate')?'scale(.94)':was;h.offsetWidth;h.style.transition='';
 phone.classList.add('an');h.style.transform='none';h.style.setProperty('--d',0);t.s.ran.forEach(b=>{if(b!==a)lay(t,b).style.visibility='hidden'});
 n.style.transform=`translate3d(${r.x+r.w/2-W()/2}px,${r.y+r.h/2-HH()/2}px,0) scale(${k})`;n.style.borderRadius=20/k+'px';n.style.opacity=0;who();rest(t);hush()}
const rest=t=>{const a=t.s.app;clearTimeout(t.iz);t.iz=setTimeout(()=>{if(!ov.on&&!moving&&t.s.app===a&&!t.busy)itrack(t)},440)};
function openApp(t,a,from){if(!t.s.ran.includes(a))t.s.ran.push(a);if(t.ws)paintWs(t);showApp(t,a,from)}
function showApp(t,a,from){const s=t.s,was=s.app,o=ov.on;ovOff();if(!s.ran.includes(a))s.ran.push(a);s.app=a;if(was===a&&!o)return;
 const n=lay(t,a),h=lay(t,'home');if(was||!from||o){itrack(t,{anim:true});hush();return}
 const r=box(from),k=r.w/W();phone.classList.remove('an');h.style.transform='none';s.ran.forEach(b=>{if(b!==a)lay(t,b).style.visibility='hidden'});
 n.style.visibility='visible';n.style.opacity=.2;setT({el:n},r.x+r.w/2-W()/2,r.y+r.h/2-HH()/2,k,20);n.offsetWidth;
 phone.classList.add('an');h.style.transform='scale(1.06)';n.style.opacity=1;setT({el:n},0,0,1,0);who();rest(t);hush()}
function closeApp(t,a){const s=t.s,i=s.ran.indexOf(a);if(i<0)return;s.ran.splice(i,1);lay(t,a)?.remove();if(s.app===a)s.app=null;
 if(t.home){const k=tasks.findIndex(x=>x.sys===a);if(k>=0)tasks.splice(k,1);return}
 if(a==='browser'){s.web=[];s.old=[];s.tabsOpen=false}if(a==='terminal')s.log=[];if(a==='notes'||a==='obsidian')s.note=null;if(a==='music'&&song.on){song.on=false;musicDraw()}}

/* its switcher */
function showOv(t,f=base()){closeMenu();quietly();hideKbd();ov.on=true;ov.t=t;ov.pos=icur(t);ov.f=f;$('#ov .fl').innerHTML='';drawOv();
 const p=$('#ov .pn');p.style.transition='none';p.style.height=f<0?'60px':'134px';p.offsetWidth;p.style.transition='';$('#ov').classList.add('on');$('#ov').classList.toggle('full',f===1);itrack(t,{anim:true});buzz();hush()}
function settle(f){ov.f=f;if(f<1&&!!D.o.hid!==f<0){D.o.hid=f<0;save()}$('#ov').classList.toggle('full',f===1);itrack(ov.t,{anim:true});hush()}
/* the switcher stays, and shows another space's apps */
function turnTo(t){const old=ov.t;if(t===old)return;const S=spaces(),d=S.indexOf(t)>S.indexOf(old)?1:-1;ov.t=t;itrack(old);at=t;ov.pos=icur(t);place();$('#ov .fl').innerHTML='';drawOv();itrack(t);if(!matchMedia('(prefers-reduced-motion:reduce)').matches)[t.el,$('#ov .labs')].forEach(n=>n.animate([{opacity:0,transform:`translateX(${d*70}px)`},{opacity:1,transform:'none'}],{duration:260,easing:'cubic-bezier(.2,.85,.25,1)'}));buzz();hush()}
function drawOv(){const t=ov.t,h=t.home,w=h?null:ws(t.ws),n=t.s.ran.length,is=id=>tasks.some(t=>t.ws===id),O=live().filter(x=>x!==w).sort((a,b)=>is(b.id)-is(a.id)),house=(t,s)=>`<span class="tl" style="${wallOf(t)}">${ic('house',s)}</span>`;
 $('#ov').classList.toggle('foc',!!focusEnd);t.el.style.backgroundImage=`url(${IMG['w-'+(h?D.wall:w.wall)]})`;
 $('#ov .labs').innerHTML=`<div class="lab">${ic('house',19)}<span class="el">${esc(nameOf(t))}</span></div>`+t.s.ran.map(a=>`<div class="lab">${appPic(t,a,20)}<span class="el">${appName(t,a)}</span></div>`).join('');
 $('#ov footer').innerHTML=n?'<button class="btn" data-a="oclear">Clear all</button>':'<span>No apps open</span>';
 $('#ov .qb').innerHTML=focusEnd?`<div class="fo">${ic('timer',24)}<div><b>Focus, ${left()} left</b><small>Everything else waits until then</small></div></div>`:
  spaces().map(x=>`<button class="it ${x===t?'on':''}" ${x===t?'aria-current="true"':''} data-a="otab:${x.key}" ${x.ws?`data-h="wsm:${x.ws}"`:''}>${x.home?house(x,24):wsTile(ws(x.ws))}<span class="lb el">${esc(nameOf(x))}</span></button>`).join('');
 $('#ov .ais').innerHTML=[null,...t.s.ran].map((a,i)=>`<button class="it ${i===Math.round(ov.pos)?'on':''}" data-a="ogo:${i}">${a?h?sysTile(a):`<span class="tl">${appIcon(a,32)}</span>`:house(t,24)}<span class="lb el">${a?appName(t,a):esc(nameOf(t))}</span></button>`).join('');
 const acts=h?[['image','Wallpaper','owall'],['plus','New','newws'],['settings','Settings','open:app:settings'],['lock','Lock','olock']]:[['timer','Focus','ofocus'],['hammer','Edit','oedit'],['shield-check','Access','oabout'],['square','Stop','ostop']];
 const y=$('#ov .gc')?.scrollLeft||0;$('#ov .fl').innerHTML=`<div class="now">${h?house(t,28):wsTile(w)}<div><h2 class="el">${esc(nameOf(t))}</h2><small>${n?n+(n===1?' app':' apps')+' open':'No apps open'}${h?'':', using '+mem(w)+' MB'}</small></div></div>
  <div class="gc">${h?'':`<button data-a="ohome"><span class="cv" style="${wall(D.wall)}"><span class="aps">${ic('house',30)}</span><strong>Home</strong></span></button>`}${O.map(x=>`<button data-a="open:ws:${x.id}" data-h="wsm:${x.id}">${cover(x)}</button>`).join('')}<button data-a="newws"><span class="cv new">${ic('plus',34)}<strong>New wadspace</strong></span></button></div>
  <div class="acts4">${acts.map(b=>`<button class="rd" data-a="${b[2]}"><span>${ic(b[0],20)}</span>${b[1]}</button>`).join('')}</div>`;$('#ov .gc').scrollLeft=y}
A.otab=(k,x,n)=>{const t=spaces().find(t=>t.key===k);if(!t)return;if(t===ov.t){goInner(t,0);return}if(D.o.bar==='go'){t.home?goHome():open(k,n.querySelector('.tl'));return}turnTo(t)};
A.ogo=i=>goInner(ov.t,+i);A.olock=()=>{closeOv();sleep()};A.owall=()=>{const t=open('app:settings');t.s.sub='wall';t.draw()};
A.ohome=()=>goHome();A.ofocus=()=>focusSheet(ov.t.ws);A.oabout=()=>about(ov.t.ws);A.oedit=()=>edit(ov.t.ws);A.ostop=()=>{const id=ov.t.ws;closeOv();A.wstop(id)};
A.opull=()=>{if(ov.f===1)settle(base());else if(ov.f<0)settle(0);else if(!focusEnd)settle(1)};
A.oclear=()=>{const t=ov.t;t.busy=1;phone.classList.add('an');t.s.ran.forEach(a=>{const n=lay(t,a);n.style.transform=n.style.transform.replace(/, ?(-?[\d.]+)px, ?0(px)?\)/,`,${-HH()}px,0)`);n.style.opacity=0});$$('#ov .lab').slice(1).forEach(n=>n.style.opacity=0);
 setTimeout(()=>{t.busy=0;[...t.s.ran].forEach(a=>closeApp(t,a));if(ov.t===t)ovOff();itrack(t,{anim:true});hush();toast('All apps in '+nameOf(t)+' are closed')},240)};
function throwApp(){const t=ov.t,i=Math.round(ov.pos),a=t.s.ran[i-1],n=lay(t,a);itrack(t,{y:-HH(),anim:true});n.style.opacity=0;
 setTimeout(()=>{closeApp(t,a);if(!ov.on||ov.t!==t)return;ov.pos=clamp(i,0,t.s.ran.length);drawOv();itrack(t,{anim:true})},220)}
{let ax,z,f0,a0;drag($('#ov'),(p,e)=>{ax=null;a0=p;if(e.target.closest('footer'))return false;f0=ov.f;z=e.target.closest('.pn')?'bar':e.target.closest('.ais')?'ais':'cards'},
 (dx,dy)=>{if(!ov.on)return;if(!ax){if(Math.hypot(dx,dy)<9)return;const v=Math.abs(dy)>Math.abs(dx);quiet=Date.now();
   ax=z==='bar'||f0===1?(v?'pull':'no'):!v?'x':dy>0?'pull':'throw'}
  if(ax==='pull'){const d=f0<0?dy-80:dy;ov.f=f0===1?clamp(1+dy/(HH()*.35),0,1):clamp(d<0?d/80:d/(HH()*.5),-1,focusEnd?0:1);itrack(ov.t)}
  if(ax==='x'){const e=(ov.pos===0&&dx>0)||(ov.pos===ov.t.s.ran.length&&dx<0);itrack(ov.t,{x:e?dx*.3:dx})}
  if(ax==='throw')itrack(ov.t,{y:Math.min(0,dy)})},
 (dx,dy,v,off)=>{if(!ov.on)return;if(!ax){if(!off&&z==='cards'&&f0!==1)tapOv(a0);return}if(ax==='no')return;quiet=Date.now();
  if(ax==='pull'){const f=ov.f,down=v.y>.35,upw=v.y<-.35;settle(f0===1?(upw||f<.72&&!down?base():1):!focusEnd&&(f>.24||down&&!f0&&dy>0)?1:upw&&dy<0||f<(f0?-.6:-.4)?-1:0);return}
  /* the home screen can be nudged but not thrown away */
  if(ax==='throw'){ov.pos&&(dy<-120||v.y<-.6)?throwApp():itrack(ov.t,{anim:true});return}
  const st=W()*OV().k+18,by=Math.abs(dx)>st*.5?Math.round(-dx/st):dx<-50||v.x<-.35?1:dx>50||v.x>.35?-1:0;ov.pos=clamp(ov.pos+by,0,ov.t.s.ran.length);itrack(ov.t,{anim:true})})}
/* a tap on a card opens it; beside them, back to the space's home screen */
function tapOv(p){if(ate)return;const t=ov.t,m=OV(),st=W()*m.k+18,o=Math.round((p.x-W()/2)/st),i=ov.pos+o;heldAt=Date.now();goInner(t,i>=0&&i<=t.s.ran.length&&Math.abs(p.x-W()/2-o*st)<W()*m.k/2&&p.y>m.y1-40?i:0)}
