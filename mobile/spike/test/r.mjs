// Home is a space like the others, and the bar goes between those that are open
import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
const bar=()=>p.ev(`[...document.querySelectorAll('#ov .qb .lb')].map(n=>n.textContent).join()`),eq=(w,a,b)=>{if(a!==b){p.bad=(p.bad||0)+1;console.log('WRONG',w,a)}};
await p.hold();await p.is('Home hold','Home/cards []');eq('bar',await bar(),'Home');await p.shot('r1');await p.up();await p.is('up','Home/home []');
await p.on('[data-k="app:files"]');await p.is('files','Home/files [files]');await p.up();await p.is('up','Home/home [files]');
await p.on('[data-k="app:settings"]');await p.hold();await p.is('Home cards','Home/cards [files,settings]');await p.shot('r2');
await p.pull();await p.is('Home menu','Home/menu [files,settings]');await p.shot('r3');await p.on('#ov .fl [data-a="open:ws:everyday"]');await sleep(200);await p.is('to Everyday','Everyday/browser [browser]');
await p.hold();eq('bar',await bar(),'Home,Everyday');await p.shot('r4');await p.on('#ov .qb [data-a="otab:home"]');await sleep(150);await p.is('Home in the bar','Home/cards [files,settings]');await p.shot('r5');
await p.on('#ov .qb [data-a="otab:ws:everyday"]');await sleep(150);await p.is('back in the bar','Everyday/cards [browser]');await p.on('#ov .qb [data-a="otab:home"]');await sleep(150);
await p.swipe([[80,400],[250,400]]);await p.tap(180,420);await p.is('its app','Home/files [files,settings]');await p.swipe([[270,788],[90,788]]);await p.is('along Home','Home/settings [files,settings]');
await p.up();await p.up();await p.is('short up at Home','Home/cards [files,settings]');await p.on('[data-a="oclear"]');await sleep(400);await p.is('Home cleared','Home/home []');
await p.on('[data-k="ws:everyday"]');await p.is('kept','Everyday/browser [browser]');await p.hold();await p.pull();await p.shot('r6');await p.on('#ov .fl [data-a="ohome"]');await sleep(200);await p.is('Home cover','Home/home []');
await p.swipe([[180,560],[180,200]]);eq('all wadspaces',await p.ev(`document.querySelector('#drawer').style.visibility`),'visible');p.end()
