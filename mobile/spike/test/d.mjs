import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="app:files"]');await p.shot('30files');await p.on('[data-a="f:docs"]');await p.shot('31docs');await p.on('[data-a="f:shop"]');await p.on('.ed');await p.shot('32text');
await p.on('#kbd [data-c="hide"]');await p.on('[data-a="back"]');
let q=await p.at('[data-a="f:hol"]');await p.t('d',...q);await sleep(600);await p.t('u');await sleep(500);await p.shot('33select');await p.on('[data-a="ftrash"]');await p.on('[data-a="ftab:trash"]');await p.shot('34trash');
await p.on('[data-a="tmenu"]');await p.shot('35menu');await p.on('[data-a="pickm:1"]');await p.shot('36confirm');await p.on('[data-a="sheetok"]');await p.shot('37empty');
await p.on('[data-a="ftab:files"]');await p.on('[data-a="f:docs"]');await p.on('[data-a="f:rent"]');await p.shot('38pdf');
console.log(p.errs);await p.close()
