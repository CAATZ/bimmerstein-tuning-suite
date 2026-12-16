import assert from "node:assert/strict";
import { mkdir, mkdtempDisposable, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, scale } from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"Donor review "));
const def=join(dir.path,"maps.xml");
const [image,other]=["A","B"].map(suffix=>join(dir.path,"Development calibration reference version 2026-12-12 - "+suffix+".bin"));
await writeFile(def,`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring></romid>
  <table name="Gain" type="1D" storageaddress="2"/>
  <table name="Alternate" type="1D" category="Trims" storageaddress="3"/>
  <table name="Curve" type="2D" sizex="2" storageaddress="3"/>
  <table name="Large map" type="3D" sizex="3" sizey="2" storageaddress="10">
    <table type="X Axis" name="Speed" storageaddress="20"/>
    <table type="Y Axis" name="Load" storageaddress="25"/>
  </table>
  <table name="Small map" type="3D" sizex="2" sizey="2" storageaddress="30">
    <table type="X Axis" name="Speed" storageaddress="40"/>
    <table type="Y Axis" name="Load" storageaddress="45"/>
  </table></rom>`);
const original=Buffer.alloc(0x50);
original.write("OKabc");
original.set([1,2,3,4,5,6],0x10);
original.set([10,15,25],0x20);
original.set([1,3],0x25);
const donor=Buffer.from(original);
donor.write("OKxyz");
donor.set([10,20,30,40],0x30);
donor.set([10,20],0x40);
donor.set([1,3],0x45);
await writeFile(image,original);
await writeFile(other,donor);
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await resize(1280,740);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Gain");
  await page.getByTestId("table-0-0").click();
  const current=page.getByTestId("cell-0-0");
  const dialog=page.getByRole("dialog",{name:"Review import"});
  const button=name=>dialog.getByRole("button",{name,exact:true});
  const search=dialog.getByRole("searchbox");
  const calibration=dialog.getByLabel("Donor calibration",{exact:true});
  const grid=(label,text)=>dialog.getByRole("table",{name:label,exact:true}).getByRole("cell").filter({hasText:text}).first().waitFor();
  const open=async()=>{
    await page.getByRole("button",{name:"Edit menu",exact:true}).click();
    await page.getByRole("button",{name:"Import into active table…",exact:true}).click();
    await grid("Donor","120");
    assert.equal(await button("Open donor BIN…").isEnabled(),true);
    assert.equal(await calibration.locator("option").count(),5);
    await search.fill("trims");
    await grid("Donor","121");
    await button("Current").click();
    await grid("Current","97");
    await button("Result").click();
    await grid("Result","121");
  };
  await current.filter({hasText:"97"}).waitFor();
  await open();
  await button("Zoom in").click();
  await button("Current").click();
  assert.equal(await button("Reset zoom").innerText(),"100%");
  await button("Result").click();
  assert.equal(await button("Reset zoom").innerText(),"110%");
  await page.screenshot({path:join(results,`import-review-${scale}.png`)});
  await search.fill("curve");
  await dialog.getByText(/matching numeric table/).waitFor();
  assert.equal(await button("Apply import").isDisabled(),true);
  await search.fill("no candidate");
  assert.equal(await calibration.locator("option").count(),0);
  await resize(460,320);
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  await button("Cancel").scrollIntoViewIfNeeded();
  assert.ok(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth));
  await page.screenshot({path:join(results,`import-review-narrow-${scale}.png`)});
  await button("Cancel").click();
  await resize(1280,740);
  await current.filter({hasText:"97"}).waitFor();
  assert.equal(await page.locator("td.changed").count(),0);
  await open();
  await button("Import 1 change").click();
  await current.filter({hasText:"121"}).waitFor();
  await current.press("Control+z");
  await current.filter({hasText:"97"}).waitFor();
  assert.equal(await page.locator(".frame").count(),1);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Large map");
  await page.getByTestId("table-0-3").click();
  await page.getByTestId("cell-1-2").click();
  await page.getByRole("button",{name:"Edit menu",exact:true}).click();
  await page.getByRole("button",{name:"Import into active table…",exact:true}).click();
  await search.fill("small");
  await button("Import 8 changes").waitFor();
  await button("Result").click();
  const result=dialog.getByRole("table",{name:"Result"});
  const values=async selector=>(await result.locator(selector).allTextContents()).map(Number);
  assert.deepEqual(await values("thead th:not(:first-child)"),[10,20,20]);
  assert.deepEqual(await values("td"),[10,20,20,30,40,40]);
  await dialog.getByLabel("Import mode").selectOption("resample");
  await dialog.getByText(/2 held at the edge/).waitFor();
  assert.deepEqual(await values("thead th:not(:first-child)"),[10,15,25]);
  assert.deepEqual(await values("td"),[10,15,20,30,35,40]);
  await button("Difference").click();
  assert.equal(await dialog.getByRole("table",{name:"Difference"}).locator("td").last().textContent(),"+34");
  await dialog.getByLabel("Selected cells only").check();
  await button("Import 1 change").waitFor();
  await button("Result").click();
  assert.deepEqual(await values("td"),[1,2,3,4,5,40]);
  await dialog.getByLabel("Selected cells only").uncheck();
  await button("Import 6 changes").waitFor();
  const fit=async()=>{
    await button("Fit").click();
    return button("Reset zoom").innerText();
  };
  const normal=await fit();
  await resize(460,320);
  assert.equal(await button("Fit").getAttribute("aria-pressed"),"true");
  await fit();
  assert.ok(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth+1 && el.scrollHeight<=el.clientHeight+1),
    "Long file names should leave the tabs, result and actions in view");
  assert.ok(await dialog.locator("h2").evaluate(el=>el.scrollHeight<=el.clientHeight+1));
  assert.ok(await result.evaluate(el=>{
    const box=el.closest("dialog").getBoundingClientRect();
    const last=el.querySelector("tbody tr:last-child td:last-child").getBoundingClientRect();
    return last.bottom<=box.bottom && document.elementFromPoint(last.x+last.width/2,last.y+last.height/2)?.tagName==="TD";
  }),"Keep the fitted result visible in a narrow review");
  await resize(1280,740);
  assert.equal(await fit(),normal);
  await page.screenshot({path:join(results,`import-review-map-${scale}.png`)});
  await button("Import 6 changes").click();
  const last=page.getByTestId("cell-1-2");
  await last.filter({hasText:"40"}).waitFor();
  await last.press("Control+z");
  await last.filter({hasText:"6"}).waitFor();
},["--def",def,"--open",image,"--open",other]);
assert.deepEqual(await readFile(image),original);
assert.deepEqual(await readFile(other),donor);
// Changing the donor must change both the visible partner and the bytes under review.
const third=join(dir.path,"C.bin");
const source=Buffer.from(original);
source[3]=45;
await writeFile(third,source);
const args=["--def",def,"--open",image,"--open",other,"--open",third];
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:740,deviceScaleFactor:scale,mobile:false});
  const button=name=>page.getByRole("button",{name,exact:true});
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Curve");
  for(const id of [2,1,0])await page.getByTestId("table-"+id+"-2").click();
  await button("Pair windows").click();
  const select=page.locator(".comparison select").first();
  assert.equal(await select.inputValue(),"1");
  const active=page.locator(".comparison .badge");
  assert.match(await active.textContent(),/Active.*A\.bin/);
  await select.selectOption("2");
  const partner=page.getByTestId("window-2-2");
  const main=page.getByTestId("window-0-2");
  const left=await partner.boundingBox(),right=await main.boundingBox();
  assert.ok(left.x+left.width<=right.x);
  await partner.getByRole("gridcell").first().click();
  assert.equal(await select.inputValue(),"0");
  assert.match(await active.textContent(),/Active.*C\.bin/);
  await main.getByRole("gridcell").first().click();
  assert.equal(await select.inputValue(),"2");
  await page.getByLabel("Comparison value").selectOption("Source");
  const current=page.getByTestId("cell-0-0");
  assert.equal(await current.locator("small").innerText(),"45.00");
  await button("Review import…").click();
  const review=page.getByRole("dialog",{name:"Review import"});
  await review.getByRole("table",{name:"Donor",exact:true}).getByRole("cell").filter({hasText:"45"}).waitFor();
  await button("Import 1 change").click();
  await review.waitFor({state:"detached"});
  await current.locator("..").locator('td.changed').first().waitFor();
  await current.press("Control+s");
  await page.getByRole("status").filter({hasText:"Saved ·"}).waitFor();
},args);
assert.deepEqual(await readFile(image),source);
assert.deepEqual(await readFile(other),donor);
assert.deepEqual(await readFile(third),source);
await runPilot(async page=>{
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Curve");
  await page.getByTestId("table-0-2").click();
  await page.getByTestId("cell-0-0").filter({hasText:"45"}).waitFor({timeout:5000});
},args);
console.log("Donor filtering, review, Undo, switching partners, Save and reopen passed.");
