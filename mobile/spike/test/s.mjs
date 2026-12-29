// the switcher's bar pushed out of the way, and remembered; the full menu's carousel
import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="ws:everyday"]');await p.hold();await p.is('bar','Everyday/cards [browser]');
await p.swipe([[180,110],[180,50]]);await p.is('pushed up','Everyday/cards, no bar [browser]');await p.shot('s1');
await p.tap(180,400);await p.is('a card','Everyday/browser [browser]');await p.hold();await p.is('remembered','Everyday/cards, no bar [browser]');
await p.up();await p.hold();await p.is('at its home','Everyday/cards, no bar [browser]');await p.shot('s2');
await p.swipe([[180,50],[180,560]]);await p.is('pulled far','Everyday/menu [browser]');await p.shot('s3');
await p.swipe([[300,350],[60,350]]);await sleep(400);await p.shot('s4');await p.is('sliding keeps the menu','Everyday/menu [browser]');
await p.swipe([[180,400],[180,200]]);await p.is('folded, still no bar','Everyday/cards, no bar [browser]');
await p.swipe([[180,300],[180,390]]);await p.is('pulled a little','Everyday/cards [browser]');await p.up();await p.hold();await p.is('bar is back','Everyday/cards [browser]');
await p.pull();await p.is('menu','Everyday/menu [browser]');await p.on('.gc [data-a="ohome"]');await sleep(200);await p.is('Home','Home/home []');
await p.hold();await p.pull();await p.shot('s5');await p.on('.gc [data-a="open:ws:everyday"]');await sleep(200);await p.is('there','Everyday/home [browser]');
await p.hold();await p.pull();await p.on('.acts4 [data-a="ostop"]');await sleep(500);await p.is('stopped','Home/home []');p.end()
