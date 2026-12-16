import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1920,height:1080,deviceScaleFactor:scale,mobile:false});
  const byName=name=>page.getByRole("button",{name,exact:true});
  const tree=page.getByRole("navigation",{name:"Open ROMs"});
  const width=async()=>Math.round((await tree.boundingBox()).width);
  for(const target of [page.locator(".tabs button:last-child").first(), byName("Minimize"),page.getByTestId("table-0-0")]){
    const box=await target.boundingBox();
    assert.ok(box.height>=27.9 && box.width>=27.9,JSON.stringify(box));
  }
  const start=await width();
  await byName("View menu").click();
  await byName("Panel widths").click();
  await byName("Widen ROMs").click();
  await page.waitForFunction(before=>document.querySelector("nav").clientWidth>before,start);
  await byName("View menu").click();
  await byName("Panel widths").click();
  await byName("Narrow ROMs").press("Enter");
  await page.waitForFunction(before=>document.querySelector("nav").clientWidth===before,start);
  await page.screenshot({path:join(results,"panels-"+scale+".png")});
  await page.getByTestId("table-0-1").click();
  await page.getByText("Raw bytes and bits",{exact:true}).click();
  const bits=page.getByTestId("flag-word").getByRole("button");
  await bits.first().waitFor();
  assert.equal(await bits.count(),8);
  assert.ok(await bits.evaluateAll(items=>items.every(item=>{
    const rect=item.getBoundingClientRect();
    return rect.width>=27.9 && rect.height>=27.9;
  })),"Each bit has a full 28 px target");
});
