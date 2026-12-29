import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="ws:everyday"]');await p.leave();await p.on('[data-k="ws:listen"]');await p.on('[data-a="play"]');await p.shot('50music');
await p.swipe([[90,788],[230,788]],{up:false});await p.shot('51slide');await p.t('u');await sleep(500);await p.on('#who');await p.shot('52about');await p.tap(180,100);
await p.on('[data-a="site:youtube"]');await p.swipe([[4,400],[120,400]]);console.log('back to start',await p.ev(`!!document.querySelector('.start')`));
await p.on('#who');await p.on('[data-a^="wfocus"]');await p.shot('53focus');await p.on('[data-a="fgo"]');await p.swipe([[180,788],[180,500]]);await p.shot('54infocus');
await p.on('[data-a="focusinfo"]');await p.on('[data-a="fend"]');
await p.swipe([[180,788],[185,600]],{end:350});await p.swipe([[180,400],[180,120]]);await p.shot('55thrown');
console.log(p.errs);await p.close()
