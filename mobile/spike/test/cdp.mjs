export const sleep=ms=>new Promise(r=>setTimeout(r,ms));
process.on('uncaughtException',e=>{console.log(e.message);process.exit(1)});
export async function page({w=360,h=800,dpr=2,touch=true}={}){
 /* each check gets a browser context of its own: they run side by side and must not share what the page keeps */
 const b=new WebSocket((await (await fetch('http://127.0.0.1:9334/json/version')).json()).webSocketDebuggerUrl);await new Promise(r=>b.onopen=r);const B=(id,method,params={})=>new Promise(r=>{b.addEventListener('message',m=>{const d=JSON.parse(m.data);if(d.id===id)r(d.result)});b.send(JSON.stringify({id,method,params}))});
 const {browserContextId}=await B(1,'Target.createBrowserContext',{disposeOnDetach:true}),{targetId}=await B(2,'Target.createTarget',{url:'about:blank',browserContextId});const s=new WebSocket('ws://127.0.0.1:9334/devtools/page/'+targetId);await new Promise(r=>s.onopen=r);
 let n=0;const w8=new Map(),errs=[];s.onmessage=m=>{const d=JSON.parse(m.data);if(d.id){w8.get(d.id)(d)}else if(d.method==='Runtime.exceptionThrown')errs.push(d.params.exceptionDetails.exception?.description?.slice(0,300)||d.params.exceptionDetails.text)};
 const c=(method,params={})=>new Promise(r=>{w8.set(++n,r);s.send(JSON.stringify({id:n,method,params}))});
 await c('Page.enable');await c('Runtime.enable');await c('Emulation.setDeviceMetricsOverride',{width:w,height:h,deviceScaleFactor:dpr,mobile:touch});if(touch)await c('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:5});
 await c('Page.navigate',{url:'file:///w/out/index.html'});await sleep(1300);
 const P={errs,c,ev:async x=>{const r=await c('Runtime.evaluate',{expression:x,returnByValue:true,awaitPromise:true});return r.result.exceptionDetails?'ERR '+r.result.exceptionDetails.exception?.description:r.result.result.value},
 shot:async f=>{const r=await c('Page.captureScreenshot',{format:'png'});(await import('fs')).writeFileSync(`/tmp/claude-1000/s/261110487722/scratchpad/pics/${f}.png`,Buffer.from(r.result.data,'base64'))},
 t:(type,x,y)=>touch?c('Input.dispatchTouchEvent',{type:{d:'touchStart',m:'touchMove',u:'touchEnd'}[type],touchPoints:type==='u'?[]:[{x,y}]}):c('Input.dispatchMouseEvent',{type:{d:'mousePressed',m:'mouseMoved',u:'mouseReleased'}[type],x,y,button:type==='m'?'left':'left',buttons:type==='u'?0:1,clickCount:1}),
 tap:async(x,y)=>{await P.t('d',x,y);await sleep(40);await P.t('u',x,y);await sleep(420)},
 /* path of points; hold ms at the start and at the end */
 swipe:async(pts,{hold=0,end=0,steps=8,gap=14,up=true}={})=>{await P.t('d',...pts[0]);await sleep(hold);for(let i=1;i<pts.length;i++)for(let k=1;k<=steps;k++){await P.t('m',pts[i-1][0]+(pts[i][0]-pts[i-1][0])*k/steps,pts[i-1][1]+(pts[i][1]-pts[i-1][1])*k/steps);await sleep(gap)}await sleep(end);if(up){await P.t('u',...pts.at(-1));await sleep(520)}},
 at:async sel=>JSON.parse(await P.ev(`(()=>{const L=[...document.querySelectorAll(${JSON.stringify(sel)})].filter(n=>{const r=n.getBoundingClientRect();return r.width&&getComputedStyle(n).visibility!=='hidden'&&r.x>=-1&&r.x<innerWidth});const n=L[0];if(!n)return 'null';n.scrollIntoViewIfNeeded?.();const r=n.getBoundingClientRect();return JSON.stringify([r.x+r.width/2,r.y+r.height/2])})()`)),
 on:async sel=>{const p=await P.at(sel);if(!p){console.log('NOT THERE',sel);return}await P.tap(...p)},
 unlock:async()=>{await P.swipe([[180,600],[180,300]]);for(const n of [1,2,3,4]){const p=await P.at(`[data-p1="${n}"]`);await P.t('d',...p);await P.t('u',...p);await sleep(60)}await sleep(600)},
 hold:()=>P.swipe([[180,788],[182,600]],{end:420}),up:()=>P.swipe([[180,788],[180,560]]),pull:()=>P.swipe([[180,122],[180,430]]),
 /* which space, and what in it: "Study/notes [browser,notes]" */
 where:()=>P.ev(`(()=>{const full=n=>{const r=n.getBoundingClientRect();return getComputedStyle(n).visibility==='visible'&&Math.abs(r.x-innerWidth/2+r.width/2)<2&&r.width>300};const w=[...document.querySelectorAll('.surf:not(.off)')].find(full);if(!w)return 'nothing';const also=[...document.querySelectorAll('.surf:not(.gone)')].filter(n=>n!==w);if(also.length)return 'ALSO SHOWING '+also.map(n=>n.getAttribute('aria-label'));const o=document.querySelector('#ov').classList,W=[...w.querySelectorAll(':scope>.win')],a=W.find(full);return w.getAttribute('aria-label')+'/'+(o.contains('on')?(o.contains('full')?'menu':document.querySelector('#ov .pn').offsetHeight<70?'cards, no bar':'cards'):a?a.dataset.w:full(w.querySelector('[data-w=home]'))?'home':'NOTHING')+' ['+W.map(n=>n.dataset.w)+']'})()`),
 is:async(what,want)=>{await sleep(130);const g=await P.where();if(g!==want){P.bad=(P.bad||0)+1;console.log('WRONG',what,'| want',want,'| got',g)}},
 end:()=>{console.log(P.bad?P.bad+' WRONG':'all right',P.errs);process.exit()},
 /* out of a wadspace: its switcher, Home in the bar, Home's own card */
 leave:async()=>{await P.hold();await P.on('#ov .qb [data-a="otab:home"]');await sleep(150);await P.tap(180,400);await sleep(200)},
 close:async()=>{s.close();b.close()}};return P}
