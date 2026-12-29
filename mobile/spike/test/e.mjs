import {page,sleep} from './cdp.mjs';const p=await page({w:1440,h:900,dpr:1,touch:false});await p.shot('40desk');await p.close();
const m=await page({w:720,h:800,dpr:1,touch:false});await m.shot('41pane');console.log(p.errs,m.errs);await m.close()
