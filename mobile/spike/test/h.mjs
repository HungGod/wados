import {page,sleep} from './cdp.mjs';const L=()=>p.ev(`JSON.stringify([[...document.querySelectorAll('.pg')].map(g=>[...g.children].map(n=>n.dataset.k)),[...document.querySelectorAll('#dock .it')].map(n=>n.dataset.k)])`);
const p=await page({w:1100,h:820,dpr:1,touch:false});await p.unlock?.call;
const drag=async(q,path,s)=>{await p.t('d',...q);await sleep(520);let a=q;for(const b of path){for(let i=1;i<=10;i++){await p.t('m',a[0]+(b[0]-a[0])*i/10,a[1]+(b[1]-a[1])*i/10);await sleep(25)}a=b;await sleep(b[2]||0)}if(s)await p.shot(s);await p.t('u',...a);await sleep(500)};
const c=await p.at('#lock');await p.swipe([[c[0],600],[c[0],300]]);for(const n of [1,2,3,4])await p.tap(...await p.at(`[data-p1="${n}"]`));await sleep(400);
console.log('start  ',await L());const ph=JSON.parse(await p.ev(`(()=>{const r=document.querySelector('#phone').getBoundingClientRect();return JSON.stringify([r.x,r.y,r.width,r.height])})()`));
let q=await p.at('[data-k="ws:work"]'),d=await p.at('#dock [data-k="app:files"]');await drag(q,[[d[0]-10,d[1],250]],'70dock');console.log('to dock',await L());
q=await p.at('[data-k="ws:study"]');await drag(q,[[ph[0]+ph[2]-6,q[1],750],[ph[0]+200,ph[1]+420,300]],'71page');console.log('to page',await L());
await p.shot('72after');
q=await p.at('[data-k="ws:study"]');await drag(q,[[ph[0]+ph[2]*.75,ph[1]+64,100]],'73bin');await p.shot('74binned');console.log('binned ',await L());await p.on('[data-a="undo"]');console.log('undone ',await L());
console.log(p.errs);await p.close()
