import {page,sleep} from './cdp.mjs';const p=await page();await p.unlock();
await p.on('[data-k="app:builder"]');await p.shot('20builder');await p.on('[data-a="bedit:study"]');await p.shot('21apps');
await p.on('[data-a="bapp:krita"]');await p.on('[data-a="btab:addons"]');await p.shot('22addons');await p.on('[data-a="btab:secrets"]');await p.shot('23secrets');await p.on('[data-a="btab:custom"]');await p.shot('24custom');
await p.on('#bname');await p.shot('25name');await p.on('#kbd [data-c="enter"]');await p.on('[data-a="bwall:ember"]');await p.on('[data-a="bbuild"]');await sleep(500);await p.shot('26build');
console.log(p.errs);await p.close()
