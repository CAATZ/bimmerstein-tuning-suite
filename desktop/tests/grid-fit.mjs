import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const id=name=>page.getByTestId(name);
  const map=id("window-2-0");
  const button=name=>map.getByRole("button",{name,exact:true});
  const settle=()=>page.evaluate(async()=>{
    await document.fonts.ready;
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r))));
  });
  const resize=async(width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await settle();
  };
  const state=async()=>{
    await settle();
    return map.evaluate(frame=>{
      const area=frame.querySelector(".scroll"),table=area.querySelector("table");
      const fit=frame.querySelector(".grid-zoom [aria-pressed]");
      const b=fit.getBoundingClientRect();
      return {viewport:[area.clientWidth,area.clientHeight],grid:[table.offsetWidth,table.offsetHeight],
        overflow:[area.scrollWidth-area.clientWidth,area.scrollHeight-area.clientHeight],
        font:getComputedStyle(table).fontSize,zoom:parseInt(frame.querySelector(".grid-zoom button:nth-child(2)").innerText),
        fitting:fit.getAttribute("aria-pressed")==="true",
        visible:fit.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)),
        clipped:[...table.querySelectorAll("td,th")].some(el=>el.scrollWidth>el.clientWidth)};
    });
  };
  await resize(1600,900);
  await page.keyboard.press("Control+F4");
  await id("window-0-0").waitFor({state:"detached"});
  for(const layout of ["Automatic","Studio"]){
    if(layout==="Studio"){
      await page.keyboard.press("Control+Alt+1");
      await page.keyboard.press("Control+F4");
      await map.waitFor({state:"detached"});
    }
    await id("table-2-0").click();
    await id("cell-15-15").waitFor();
    const original=await state();
    console.log(layout,scale,original);
    assert.ok(original.fitting && original.visible && !original.clipped);
    assert.deepEqual(original.overflow,[0,0]);
    await page.screenshot({path:join(results,"grid-fit-"+layout+"-"+scale+".png")});
    await button("Zoom grid in").click();
    const manual=await state();
    assert.equal(manual.zoom,original.zoom+10);
    assert.equal(manual.fitting,false);
    await resize(1920,1080);
    assert.equal((await state()).font,manual.font);
    await page.keyboard.press("Control+0");
    const reset=await state();
    assert.equal(reset.zoom,100);
    assert.equal(reset.fitting,false);
    await resize(1600,900);
    await button("Fit").click();
    assert.deepEqual(await state(),original);
    await resize(1280,720);
    assert.deepEqual((await state()).overflow,[0,0],"Folded map fits with both docks open");
    await resize(540,360);
    assert.ok((await state()).visible,"Keep Fit reachable even when table commands collapse");
    await resize(1920,1080);
    assert.deepEqual((await state()).overflow,[0,0]);
    await resize(1600,900);
    assert.deepEqual(await state(),original);
  }
  await resize(3440,1440);
  await page.keyboard.press("Control+Alt+3");
  const expanded=await state();
  assert.equal(expanded.zoom,140);
  assert.ok(expanded.fitting && !expanded.clipped);
  assert.deepEqual(expanded.overflow,[0,0]);
});
