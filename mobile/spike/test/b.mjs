import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.swipe([[180,560],[180,200]]);await p.shot('10drawer');await p.swipe([[180,120],[180,500]]);
await p.swipe([[180,5],[180,400]]);await p.shot('11shade');await p.swipe([[180,700],[180,200]]);
let q=await p.at('[data-k="ws:listen"]');await p.t('d',...q);await sleep(600);await p.shot('12hold');
await p.t('m',q[0]+20,q[1]-20);await sleep(50);for(let i=1;i<=12;i++){await p.t('m',q[0]+i*4,q[1]-20-i*16);await sleep(40)}await p.shot('13drag');await p.t('u');await sleep(500);await p.shot('14dropped');
q=await p.at('[data-k="ws:work"]');const r=await p.at('[data-k="ws:code"]');await p.t('d',...q);await sleep(550);for(let i=1;i<=10;i++){await p.t('m',q[0]+(r[0]-q[0])*i/10,q[1]+(r[1]-q[1])*i/10);await sleep(30)}await sleep(250);await p.shot('15aim');await p.t('u');await sleep(500);await p.shot('16grouped');
console.log(await p.ev(`document.querySelectorAll('.tl.gp').length`),p.errs);await p.close()
