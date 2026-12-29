import {mkdtempDisposable,readFile,writeFile,mkdir,copyFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Updates "));
const fixtureDir=process.env.BIMMERSTEIN_UPDATE_FIXTURE_DIR;
const fixture=!!fixtureDir;
await runPilot(async page=>{
  page.setDefaultTimeout(8000);
  const button=name=>page.getByRole("button",{name,exact:true});
  await button("Help menu").click();
  await button("Software updates…").click();
  const panel=page.getByRole("dialog",{name:"Software updates"});
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:740,height:520,deviceScaleFactor:scale,mobile:false});
  const automatic=panel.getByLabel("Check for updates automatically");
  const download=panel.getByLabel("Download updates automatically");
  await automatic.waitFor();
  assert.ok(await automatic.isChecked());
  assert.ok(!await download.isChecked());
  if(fixture){
    const {payload}=JSON.parse(await readFile(join(fixtureDir,"windows.json"),"utf8"));
    const {version}=JSON.parse(Buffer.from(payload,"base64").toString("utf8"));
    await panel.getByRole("button",{name:"Close",exact:true}).click();
    await button("Update available").waitFor();
    await button("Update available").click();
    await panel.getByText(`Available ${version}`,{exact:true}).waitFor();
    await page.screenshot({path:join(results,"available.png"),scale:"css"});
    assert.ok(await panel.evaluate(el=>el.scrollWidth<=el.clientWidth && el.getBoundingClientRect().bottom<=innerHeight));
    await panel.getByRole("button",{name:"Download update"}).click();
    await panel.getByRole("button",{name:"Open download folder"}).waitFor();
    await panel.getByText(/Verified/).first().waitFor();
  }else{
    await panel.getByRole("button",{name:"View releases"}).waitFor();
  }
  await automatic.uncheck();
  await page.waitForFunction(()=>document.querySelector('dialog[aria-label="Software updates"] input')?.disabled===false);
  assert.ok(await download.isDisabled());
  if(fixture){
    await panel.getByRole("button",{name:"Check for updates",exact:true}).click();
    await panel.getByText(/Verified/).first().waitFor();
  }
  await panel.getByRole("button",{name:"Close",exact:true}).click();
  await button("Settings").click();
  await page.getByRole("dialog",{name:"Settings"}).getByRole("button",{name:"Software updates…"}).click();
  await automatic.waitFor();
  assert.ok(!await automatic.isChecked());
  await panel.getByRole("button",{name:"Close",exact:true}).click();
  await page.getByRole("dialog",{name:"Settings"}).getByRole("button",{name:"Cancel"}).click();
  const prefs=JSON.parse(await readFile(join(dir.path,"settings.json"),"utf8")).updates;
  assert.equal(prefs.automatic,false);
  assert.equal(prefs.download,false);
  console.log("Update defaults, opt-out, Help, Settings and available actions passed",fixture);
},["--demo"],dir.path);

if(fixture){
  // Restore a signed offer from today with no package. Opting into downloads
  // should work after restart even if another network check isn't due yet.
  await using resumed=await mkdtempDisposable(join(results,"Cached update "));
  const updates=JSON.parse(await readFile(join(dir.path,"settings.json"),"utf8")).updates;
  assert.ok(updates.attempted>0 && updates.checked>0);
  await writeFile(join(resumed.path,"settings.json"),JSON.stringify({updates:{...updates,automatic:true,download:true}}));
  await mkdir(join(resumed.path,"updates"));
  await copyFile(join(dir.path,"updates","windows.json"),join(resumed.path,"updates","windows.json"));
  await runPilot(async page=>{
    page.setDefaultTimeout(7000);
    await page.getByRole("button",{name:"Update available",exact:true}).click();
    const panel=page.getByRole("dialog",{name:"Software updates"});
    await panel.getByRole("button",{name:"Open download folder"}).waitFor();
    assert.ok(await panel.getByLabel("Download updates automatically").isChecked());
    await panel.getByRole("button",{name:"Close",exact:true}).click();
    const saved=JSON.parse(await readFile(join(resumed.path,"settings.json"),"utf8")).updates;
    assert.equal(saved.attempted,updates.attempted);
    console.log("Opted-in download of a cached offer after restart passed.");
  },["--demo"],resumed.path);
}
