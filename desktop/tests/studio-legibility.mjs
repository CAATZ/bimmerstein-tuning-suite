import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,scale,results} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  async function resize(width,height,percent){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(async size=>{
      document.documentElement.style.fontSize=size+"%";
      await document.fonts.ready;
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
    },percent);
  }
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  const plot=studio.getByLabel("Plot",{exact:true});
  const last=studio.getByTestId("analysis-255");
  await resize(1000,700,100);
  await page.getByTestId("table-2-0").click();
  await page.keyboard.press("Control+Shift+m");
  await button("MAF scaling").click();
  await studio.getByLabel("Flow multiplier").fill("0.25");
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await button("Source").click();
  for(const [w,h,percent] of [[540,360,125],[480,320,100],[760,480,112.5],[1000,700,100]]){
    await resize(w,h,percent);
    await button("Fit").click();
    await last.click();
    const metrics=await last.evaluate(td=>{
      const grid=td.closest(".scroll");
      return {digits:parseFloat(getComputedStyle(td).fontSize),
        header:parseFloat(getComputedStyle(grid.querySelector("thead th")).fontSize),
        limited:grid.scrollHeight>grid.clientHeight || grid.scrollWidth>grid.clientWidth};
    });
    assert.ok(metrics.digits>=10 && metrics.header>=10,"Readable Fit at "+w+" px "+JSON.stringify(metrics));
    if(metrics.limited)assert.match(await button("Fit").innerText(),/scroll/i);
    assert.equal(await last.getAttribute("aria-selected"),"true");
    const target=studio.locator("#studio-target");
    assert.match(await target.innerText(),/Result.*MAF · Folded/s);
    assert.ok(await target.evaluate(el=>{
      const r=el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));
    }),"Destination visible before Apply");
    if(w===540)await page.screenshot({path:join(results,"studio-target-"+scale+".png")});
  }
  await plot.selectOption("Overview");
  assert.equal(await studio.getByRole("grid").getAttribute("aria-readonly"),"true");
  await last.press("ArrowLeft");
  assert.equal(await studio.getByTestId("analysis-254").getAttribute("aria-selected"),"true");
  await plot.selectOption("Transfer");
  const sample=studio.getByRole("slider",{name:"Transfer sample"});
  await sample.press("Home");
  assert.match(await sample.getAttribute("aria-valuetext"),/1 of 256.*0 V/);
  await sample.press("ArrowRight");
  assert.equal(await sample.inputValue(),"2");
  await sample.press("End");
  assert.match(await sample.getAttribute("aria-valuetext"),/256 of 256.*5 V/);
  assert.ok(await sample.evaluate(el=>el===document.activeElement));
  await page.screenshot({path:join(results,"studio-transfer-keyboard-"+scale+".png")});
  await plot.selectOption("Grid");
  assert.equal(await last.getAttribute("aria-selected"),"true");
  await button("Cancel").click();
  console.log("Studio legibility, destination, overview and transfer keyboard selection passed.");
});
