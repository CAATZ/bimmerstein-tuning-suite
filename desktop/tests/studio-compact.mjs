import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,scale,results} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(3000);
  const cdp=await page.context().newCDPSession(page);
  async function resize(width,height,percent){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    // Match setTheme's 87.5% root font at 100% UI size.
    await page.evaluate(value=>document.documentElement.style.fontSize=value*.875+"%",percent);
    await page.evaluate(()=>document.fonts.ready);
  }
  const dialog=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>dialog.getByRole("button",{name,exact:true});
  const grid=dialog.locator(".scroll");
  const bounds=()=>grid.evaluate(el=>[el.clientWidth,el.clientHeight,el.scrollWidth,el.scrollHeight]);
  const last=dialog.getByTestId("analysis-255");
  await resize(1000,700,100);
  await page.getByTestId("table-2-0").click();
  await page.keyboard.press("Control+Shift+m");
  await dialog.getByRole("button",{name:"MAF scaling",exact:true}).click();
  await dialog.getByLabel("Flow multiplier").fill("0.25");
  await button("Preview").click();
  await dialog.locator("button:enabled").filter({hasText:"Apply to table"}).waitFor();
  assert.match(await dialog.locator(".axis-units").innerText(),/Definition voltage axis/);
  const opening=await bounds();
  assert.deepEqual(opening.slice(0,2),opening.slice(2),"MAF Result fits when first shown");
  assert.equal(await button("Fit").getAttribute("aria-pressed"),"true");
  await button("Zoom in").click();
  const manual=await button("Reset zoom").innerText();
  await button("Source").click();
  assert.equal(await button("Fit").getAttribute("aria-pressed"),"true");
  await button("Reset zoom").click();
  assert.equal(await last.evaluate(el=>getComputedStyle(el).fontSize),"15px");
  await button("Result").click();
  assert.equal(await button("Reset zoom").innerText(),manual,"A layer change must keep the chosen zoom");
  await button("Fit").click();
  const initial=await bounds();
  const textSize=()=>dialog.evaluate(el=>getComputedStyle(el).fontSize);
  const initialText=await textSize();
  for(const [w,h,font] of [[540,360,125],[480,320,100],[1000,700,100]]){
    await resize(w,h,font);
    assert.ok(await dialog.getByRole("group",{name:"Task",exact:true}).evaluate(el=>el.scrollWidth<=el.clientWidth+1),
      "All MAF tasks fit beside the window buttons at "+w);
    assert.ok(await button("Close Studio").evaluate(el=>{
      const r=el.getBoundingClientRect(),previous=el.previousElementSibling.getBoundingClientRect();
      return r.right<=innerWidth && r.width===previous.width && r.top===previous.top && r.height===previous.height;
    }),"Close stays aligned with Maximize at "+w);
    for(const layer of ["Source","Difference","Result"]){
      await button(layer).click();
      await button("Fit").click();
      if(layer==="Source")assert.ok(await dialog.locator(".destination h2 span").evaluate(
        el=>el.getClientRects().length===1 && el.scrollWidth<=el.clientWidth+1
      ),"Keep the destination dimensions together");
      await last.click();
      const info=await last.evaluate(el=>{
        const grid=el.closest(".scroll"),header=grid.querySelector("thead"),rect=el.getBoundingClientRect();
        return {height:grid.clientHeight,minimum:header.offsetHeight+2*el.offsetHeight,
          visible:document.elementFromPoint(rect.x+rect.width/2,rect.y+rect.height/2)===el};
      });
      assert.ok(info.height>=info.minimum && info.visible,layer+" needs space for the headers and a visible final row "+JSON.stringify(info));
      assert.equal(await last.getAttribute("aria-selected"),"true");
      assert.ok(await dialog.locator(".readout").getByText("5 V",{exact:true}).first().isVisible(),
        layer+" keeps the selected voltage visible");
      assert.ok(await dialog.locator(".review").evaluate(el=>el.scrollWidth<=el.clientWidth),
        "The footer and selected value fit without shifting the grid");
      assert.ok(await dialog.locator(".readout strong").evaluate(el=>el.scrollWidth<=el.clientWidth),
        "The selected MAF reading includes its unit");
      if(w===540 && layer==="Source")await page.screenshot({path:join(results,"compact-maf-"+scale+".png")});
      assert.ok(await button("Apply to table").evaluate(el=>{
        const r=el.getBoundingClientRect();
        return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===el;
      }));
    }
  }
  assert.equal(await textSize(),initialText,"Compare Fit at the same text size");
  assert.deepEqual(await bounds(),initial,"Returning to the original dimensions restores the initial MAF fit");
  assert.deepEqual(initial.slice(0,2),initial.slice(2),"Fit shows all 256 folded points");
  await button("Cancel").click();
  console.log("MAF selection, compact Fit, final cell and restored bounds passed.");
});
