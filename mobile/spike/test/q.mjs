// what else moves between spaces: the Builder, taking an app away, stopping, focus, a notification, the options
import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="ws:listen"]');await p.on('[data-a="play"]');await p.up();await p.on('.surf:not(.off) [data-a="app:browser"]');await p.hold();await p.pull();await p.on('[data-a="oedit"]');await sleep(300);await p.is('edit','Home/builder [builder]');
await p.on('[data-a="bapp:browser"]');console.log('taken app closed',await p.ev(`document.querySelectorAll('.surf[aria-label=Listen]>.win').length===1`));await p.up();await p.is('Home','Home/home [builder]');
await p.on('[data-k="ws:study"]');await p.on('#who');await p.on('#sheet [data-a^="wstop"]');await sleep(500);await p.is('stopped','Home/home [builder]');
await p.on('[data-k="ws:study"]');await p.hold();await p.pull();await p.on('[data-a="ofocus"]');await p.on('[data-a="fgo"]');await p.is('focus','Study/home []');
await p.on('.surf:not(.off) [data-a="app:notes"]');await p.hold();await p.shot('q1');await p.pull();await p.is('stays','Study/cards [notes]');await p.up();await p.is('home in focus','Study/home [notes]');
await p.on('[data-a="focusinfo"]');await p.on('[data-a="fend"]');await p.swipe([[250,5],[250,400]]);await p.on('#shade [data-a="note:n2"]');await sleep(300);await p.is('a notification','Home/messages [builder,messages]');await p.up();
await p.on('[data-k="app:settings"]');await p.on('[data-a="sub:spike"]');await p.on('[data-a="opt:up/home"]');await p.on('[data-a="opt:bar/go"]');await p.shot('q2');await p.up();
await p.on('[data-k="ws:study"]');await p.up();await p.is('option up','Home/home [builder,messages,settings]');await p.hold();await p.on('#ov .qb [data-a="otab:ws:study"]');await sleep(200);await p.is('option bar','Study/home [notes]');p.end()
