import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const cdp=await page.context().newCDPSession(page);
  const size=async(width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
  };
  const id=name=>page.getByTestId(name);
  await size(3440,1440);
  const distance=await id("window-0-0").evaluate(el=>{
    const mid=node=>{const b=node.getBoundingClientRect();return (b.top+b.bottom)/2;};
    return Math.abs(mid(el.querySelector(".vertical"))-mid(el.querySelector("tbody")));
  });
  await size(1440,870);
  await id("table-2-1").click();
  const frame=id("window-2-1"),cell=id("cell-0-32");
  await cell.dblclick();
  await cell.locator("input").fill("122.50");
  await page.keyboard.press("Enter");
  await cell.filter({hasText:"122.50"}).waitFor();
  for(const name of ["Fit","Reset grid zoom"]){
    await frame.getByRole("button",{name,exact:true}).click();
    await cell.focus();
    const gap=await cell.evaluate(td=>{
      const mark=getComputedStyle(td,"::before"),range=document.createRange();
      range.selectNodeContents(td);
      return td.getBoundingClientRect().right-range.getBoundingClientRect().right-
        parseFloat(mark.right)-parseFloat(mark.borderRightWidth)-parseFloat(mark.backgroundSize);
    });
    await frame.screenshot({path:join(results,"marker-"+name.split(" ")[0]+"-"+scale+".png")});
    assert.ok(gap>=0.5,"The last digit overlaps the edit corner at "+name+" ("+gap+" px)");
  }
  await page.keyboard.press("Control+z");
  assert.ok(distance<2,"Axis title is "+distance+" px from the center of the rendered rows");
});
