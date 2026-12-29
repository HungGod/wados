import {page,sleep} from './cdp.mjs';const p=await page();
await p.shot('01lock');await p.unlock();await p.shot('02home');
await p.on('[data-k="ws:everyday"]');await sleep(200);await p.shot('03browser');
await p.on('.addr input');await p.shot('04kbd');
for(const k of 'harbour'.split('')){const q=await p.at(`#kbd [data-c="${k}"]`);await p.t('d',...q);await p.t('u',...q)}
await p.on('#kbd [data-c="enter"]');await sleep(300);console.log('kbd after go',await p.ev(`document.querySelector('#kbd').classList.contains('on')`));await p.shot('05results');
await p.leave();await p.shot('06home');
await p.on('[data-k="ws:study"]');await p.shot('07study');
await p.swipe([[180,788],[185,600]],{end:350});await sleep(300);await p.shot('08cards');
console.log(p.errs);await p.close()
