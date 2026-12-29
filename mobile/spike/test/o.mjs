// a wadspace is a small phone of its own
import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();const ap=a=>p.on(`.surf:not(.off) [data-a="app:${a}"]`);
await p.on('[data-k="ws:study"]');await p.is('opens','Study/home []');await ap('browser');await p.is('app','Study/browser [browser]');await p.up();await p.is('up','Study/home [browser]');
await ap('notes');await p.up();await ap('terminal');await p.swipe([[90,788],[270,788]]);await p.is('along','Study/notes [browser,notes,terminal]');
await p.hold();await p.is('hold','Study/cards [browser,notes,terminal]');await p.shot('o1');
await p.swipe([[180,122],[180,260]],{up:false});await p.shot('o2');await p.t('u');await sleep(500);await p.is('pull','Study/menu [browser,notes,terminal]');await p.shot('o3');
await p.swipe([[180,720],[180,540]]);await p.is('icons up','Study/cards [browser,notes,terminal]');await p.pull();await p.on('#ov .ais [data-a="ogo:3"]');await p.is('icon','Study/terminal [browser,notes,terminal]');
await p.hold();await p.swipe([[180,420],[180,140]]);await p.is('thrown','Study/cards [browser,notes]');
for(let i=0;i<3;i++)await p.swipe([[90,400],[270,400]]);await p.shot('o4');await p.swipe([[180,420],[180,140]]);await p.is('home stays','Study/cards [browser,notes]');
await p.tap(180,420);await p.is('home card','Study/home [browser,notes]');await p.swipe([[4,400],[120,400]]);await p.is('back stays','Study/home [browser,notes]');
await p.up();await p.on('[data-a="oclear"]');await sleep(400);await p.is('clear','Study/home []');await p.hold();await p.is('none open','Study/cards []');await p.shot('o5');p.end()
