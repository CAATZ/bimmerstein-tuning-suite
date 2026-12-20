import assert from "node:assert/strict";
import {join} from "node:path";
import {results, runPilot, scale} from "./pilot.mjs";

// The native pickers are separate. Exercise access with no definitions and no
// ROMs, including a short viewport where the file choice must stay reachable.
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const button=name=>page.getByRole("button",{name,exact:true});
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await resize(1000,700);
  assert.equal(await page.getByTestId("rom-0").count(),0);
  await button("Compare menu").click();
  await button("Compare BINs…").click();
  const dialog=page.getByRole("dialog",{name:"Compare BINs"});
  await dialog.getByText(/No definitions are required/).waitFor();
  assert.equal(await dialog.getByRole("combobox").count(),0);
  const browse=button("Compare files…");
  assert.ok(await browse.isEnabled());
  await resize(460,320);
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  await browse.focus();
  assert.ok(await browse.evaluate(el=>{
    const r=el.getBoundingClientRect();
    return el===document.activeElement && document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===el;
  }));
  await dialog.screenshot({path:join(results,"raw-compare-empty-"+scale+".png")});
  await dialog.getByRole("button",{name:"Close",exact:true}).click();
  await dialog.waitFor({state:"hidden"});
  assert.equal(await page.getByTestId("rom-0").count(),0);
},[]);
