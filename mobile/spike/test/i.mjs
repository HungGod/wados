import {page,sleep} from './cdp.mjs';const p=await page({w:412,h:780});await p.unlock();
// a wadspace made from nothing, built, opened; a note written in it
await p.on('[data-k="app:builder"]');await p.on('[data-a="newws"]');for(const k of 'zoo'){const q=await p.at(`#kbd [data-c="${k}"]`);await p.t('d',...q);await p.t('u',...q)}await p.on('#kbd [data-c="enter"]');await p.shot('80new');
await p.on('[data-a="bapp:notes"]');await p.on('[data-a="bbuild"]');await sleep(3500);await p.on('.ft2 [data-a^="open:ws"]');await p.on('[data-a="app:notes"]');await p.on('[data-a="notenew"]');for(const k of 'hi'){const q=await p.at(`#kbd [data-c="${k}"]`);await p.t('d',...q);await p.t('u',...q)}await p.shot('81note');
await p.on('#kbd [data-c="hide"]');await p.on('[data-a="back"]');await p.shot('82notes');await p.swipe([[200,770],[200,480]]);await p.shot('83home');
console.log('names',await p.ev(`JSON.parse(localStorage['wados-mobile-spike']).ws.map(w=>w.name).join()`));console.log('kept',await p.ev(`JSON.parse(localStorage['wados-mobile-spike']).ws.at(-1).name`),p.errs);await p.close()
