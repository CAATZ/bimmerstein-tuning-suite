import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const toolbar=page.getByRole("toolbar",{name:"Editor",exact:true});
  assert.equal(await toolbar.evaluate(el=>el.dispatchEvent(new MouseEvent("contextmenu",{bubbles:true,cancelable:true}))),false,"Suppress the WebView menu on the editor chrome");
  const cdp=await page.context().newCDPSession(page);
  for(const [width,height] of [[1280,740],[1000,700],[540,390],[420,320],[1920,1080],[3440,1440]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
    for(const name of ["Editor","Table"]){
      const bar=page.getByRole("toolbar",{name,exact:true});
      const missed=await bar.evaluate(el=>[...el.querySelectorAll("button,select,input")].filter(item=>{
        const b=item.getBoundingClientRect();
        return b.width && (b.height<27.9 || b.width<27.9 || b.right>innerWidth+1 || b.left<0);
      }).map(el=>[el.ariaLabel||el.innerText,el.offsetWidth,el.offsetHeight]));
      assert.deepEqual(missed,[],name+" "+width+" "+JSON.stringify(missed));
    }
    if(width===1000){
      const header=page.getByTestId("window-0-0").locator(".metadata");
      assert.match(await header.innerText(),/ADDR 0x0140/);
      assert.ok((await header.boundingBox()).height<=32,"Keep short table metadata on one compact line");
    }
    if(width===1000 || width===420 || width===3440)await page.screenshot({path:join(results,"controls-"+width+"-"+scale+".png")});
  }
  await page.keyboard.press("Alt+e");
  const menu=page.locator(".menubar .panel");
  await menu.getByRole("button",{name:/Revert table/}).focus();
  await menu.getByText(/clear this table’s Undo/).first().waitFor();
  await page.keyboard.press("Escape");
  assert.ok(await page.getByRole("button",{name:"Edit menu"}).evaluate(el=>el===document.activeElement));
});
