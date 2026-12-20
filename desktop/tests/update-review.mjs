// Offline debug rehearsal. The fixture contains only text and cannot run Setup.
import {mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results,scale} from "./pilot.mjs";

assert.ok(process.env.BIMMERSTEIN_UPDATE_FIXTURE_DIR,"Set the offline fixture directory first.");
assert.ok(!process.env.PILOT_BUILD || process.env.PILOT_BUILD==="debug","Use the debug rehearsal build.");
process.env.BIMMERSTEIN_UPDATE_FIXTURE_SETUP="1";
await using dir=await mkdtempDisposable(join(results,"Update review "));
await writeFile(join(dir.path,"settings.json"),JSON.stringify({editor:{fontSize:14,appearance:"Light"}}));
await runPilot(async page=>{
  page.setDefaultTimeout(5500);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:800,height:560,deviceScaleFactor:scale,mobile:false});
  const cell=page.getByTestId("cell-0-0").first();
  const before=await cell.innerText();
  await cell.press("PageUp");
  await page.locator("td.changed").first().waitFor();
  const edited=await cell.innerText();
  assert.notEqual(edited,before);
  await page.getByRole("button",{name:"Update available",exact:true}).click();
  const dialog=page.getByRole("dialog",{name:"Software updates"});
  const button=name=>dialog.getByRole("button",{name,exact:true});
  await button("Download update").click();
  await dialog.getByText(/Verified.*Setup\.exe/).waitFor();
  await button("Install update…").click();
  await button("Close and install").waitFor();
  await page.screenshot({path:join(results,"setup-confirm.png"),scale:"css"});
  await button("Close and install").click();
  const save=page.getByRole("dialog",{name:"Save before updating"});
  await save.getByRole("button",{name:"Save all and install"}).waitFor();
  await save.getByRole("button",{name:"Keep editing"}).click();
  assert.equal(await cell.innerText(),edited);
  await cell.press("Control+z");
  await page.locator("td.changed").first().waitFor({state:"hidden"});
  assert.equal(await cell.innerText(),before);
  console.log("Setup review and Keep editing preserved the unsaved document and Undo history.");
},["--demo"],dir.path);
