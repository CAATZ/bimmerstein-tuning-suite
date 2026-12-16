import assert from "node:assert/strict";
import { mkdtempDisposable, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, scale } from "./pilot.mjs";

// Equivalent physical addresses prefer the partial definition. Same names at
// different offsets must remain independently selectable through both branches.
await using dir = await mkdtempDisposable(join(results, "ROM sections "));
const paths = ["whole.xml","cal.xml"].map(name=>join(dir.path,name));
const bin = join(dir.path,"Dual frame test.bin");
function xml(full) {
  const table=(name,addr)=>'<table type="1D" category="Trims" name="'+name+'" storageaddress="'+addr+'"/>';
  return '<rom><romid><xmlid>DUAL</xmlid><submodel>MS41.1</submodel><internalidstring>OK</internalidstring>'+
    '<internalidaddress>'+(full?"14010":"10")+'</internalidaddress><filesize>'+(full?"256kb":"24kb")+'</filesize></romid>'+
    (full ? table("Shared", "20000")+table("Full only", "20001")+table("Physical alias","14021")
          : table("Shared","20")+table("Partial [RPM]","21"))+'</rom>';
}
const bytes=Buffer.alloc(0x40000);
bytes.write("OK",0x14010);
bytes[0x14020]=17;
bytes[0x20000]=24;
await writeFile(bin,bytes);
await writeFile(paths[0],xml(true));
await writeFile(paths[1],xml(false));
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:paths}));
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:740,deviceScaleFactor:scale,mobile:false});
  const nav=page.getByRole("navigation",{name:"Open ROMs"});
  const filter=nav.getByRole("searchbox");
  const partial=nav.getByRole("button",{name:"Partial BIN (24 KB)",exact:true});
  await partial.waitFor();
  await nav.getByRole("button",{name:"Full BIN (256 KB)",exact:true}).waitFor();
  await partial.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  assert.equal(await page.evaluate(()=>document.activeElement.dataset.testid),"table-0-0");
  await page.keyboard.press("Enter");
  const cell=page.getByTestId("cell-0-0");
  await cell.filter({hasText:"17"}).waitFor();
  await cell.press("PageUp");
  await page.getByTestId("original").filter({hasText:"17"}).waitFor();
  await page.locator("aside dt").filter({hasText:"Difference"}).locator("+ dd").filter({hasText:"+1"}).waitFor();
  await nav.getByTitle("Unsaved changes").first().waitFor();
  const chips=page.locator("footer .checksum");
  assert.deepEqual(await chips.allTextContents(),["Checksum pending"]);
  await page.screenshot({path:join(results,"rom-sections-"+scale+".png")});
  await page.keyboard.press("Control+z");
  await cell.filter({hasText:"17"}).waitFor();
  assert.equal(await chips.count(),4);
  assert.match((await chips.allTextContents()).join(" "),/Boot .*Program .*Cal .*Verify /);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:540,height:360,deviceScaleFactor:scale,mobile:false});
  await page.locator("footer .checksum").first().waitFor();
  assert.ok(await page.locator('footer').evaluate(el=>el.clientWidth>=el.scrollWidth));
  await page.screenshot({path:join(results,"rom-sections-small-"+scale+".png")});
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:740,deviceScaleFactor:scale,mobile:false});
  await filter.fill("[");
  assert.equal(await nav.locator(".entry").count(),1);
  await page.getByRole("button",{name:"Regular expression"}).click();
  await filter.fill("^Shared$");
  assert.equal(await nav.locator(".entry").count(),2);
  await filter.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await cell.filter({hasText:"24"}).waitFor();
  await filter.fill(".");
  assert.equal(await nav.locator(".entry").count(),4);
  await filter.press("Escape");
  assert.equal(await nav.locator(".entry").count(),2);
  await page.getByRole("button",{name:"File menu"}).click();
  await page.getByRole("button",{name:"Definitions and ROM properties…"}).click();
  const details=page.getByRole("dialog",{name:"ROM properties"});
  assert.match(await details.innerText(),/4 tables/);
  assert.match(await details.innerText(),/262144 bytes/);
  await details.getByRole("button",{name:"Close",exact:true}).click();
  await page.getByRole("button",{name:"Layouts",exact:true}).click();
  const gallery=page.getByRole("dialog",{name:"Arrange windows"});
  await gallery.getByLabel("Layout name").fill("Same name in two sections");
  await gallery.getByRole("button",{name:"Save layout"}).click();
  await gallery.waitFor({state:"hidden"});
  console.log("Dual ROM sections, preferred aliases, regex fallback, keyboard, inspector and checksum chips passed.");
},["--open",bin],dir.path);
assert.deepEqual(await readFile(bin),bytes);
const other=join(dir.path,"New file.bin");
await writeFile(other,bytes);
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  await page.getByTestId("rom-0").waitFor();
  await page.getByRole("button",{name:"Layouts",exact:true}).click();
  await page.getByRole("button",{name:"Open group"}).click();
  await page.getByRole("status").filter({hasText:/Layout applied/}).waitFor();
  assert.equal(await page.locator(".frame").count(),2,"A saved group must retain the identity of both Shared parameters");
  for(const value of ["17","24"])await page.locator(".frame").getByRole("gridcell",{name:new RegExp(value)}).first().waitFor();
  console.log("Saved group opened distinct full and partial parameters in the other ROM.");
},["--open",other],dir.path);
assert.deepEqual(await readFile(other),bytes);
