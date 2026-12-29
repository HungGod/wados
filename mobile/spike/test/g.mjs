import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="app:messages"]');await p.on('[data-a="sub:chat"]');await p.on('#msg');for(const k of 'yes'){const q=await p.at(`#kbd [data-c="${k}"]`);await p.t('d',...q);await p.t('u',...q)}await p.shot('60msgkbd');await p.on('#kbd [data-c="enter"]');await p.shot('61sent');
await p.swipe([[180,788],[180,500]]);await p.on('[data-k="app:camera"]');await p.on('[data-a="snap"]');await p.shot('62cam');
await p.swipe([[180,788],[180,500]]);await p.on('[data-k="app:phone"]');await p.shot('63phone');await p.on('[data-a="dial:Mina"]');await p.shot('64call');await p.on('[data-a="hang"]');
await p.swipe([[180,788],[180,500]]);await p.on('[data-k="app:settings"]');await p.shot('65settings');await p.on('[data-a="sub:spike"]');await p.on('[data-a="opt:open/icons"]');await p.swipe([[180,788],[180,500]]);await p.shot('66small');
await p.swipe([[300,640],[60,640]]);await p.shot('67page2');await p.on('[data-k="group:g1"]');await p.shot('68group');
console.log(p.errs);await p.close()
