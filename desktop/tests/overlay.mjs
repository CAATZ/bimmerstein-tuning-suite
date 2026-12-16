import assert from "node:assert/strict";
import {mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Overlay units "));
const def=join(dir.path,"curve.xml"),bin=join(dir.path,"curve.bin");
const bytes=Buffer.alloc(24576);
bytes.write("OK");
bytes.set([80,120,190],0x200);
await writeFile(bin,bytes);
await writeFile(def,`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
  <table name="Temperature" type="2D" storageaddress="100" sizex="3" logparam="P4">
  <scaling units="V" expression="x" format="0"/>
  <table type="X Axis" name="Coolant" storageaddress="200" logparam="P2">
  <scaling units="°F" expression="x" format="0"/></table></table></rom>`);
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1440,height:840,deviceScaleFactor:scale,mobile:false});
  await page.getByRole("searchbox").fill("Temperature");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await page.evaluate(()=>{
    const readings=new BroadcastChannel("logger-overlay");
    readings.postMessage({P2:{"°C":90,"°F":194},P4:{"V [peak]":3.5,"rpm":3500}});
    readings.close();
  });
  await page.getByTestId("x-2").and(page.locator(".tracked")).waitFor();
  await page.locator("aside").getByText("194 °F").waitFor();
  await page.locator("aside").getByText(/No matching unit/).waitFor();
  assert.equal(await page.locator(".tracked").count(),1);
  await page.locator(".tracked").waitFor({state:"detached"});
},["--def",def,"--open",bin]);
