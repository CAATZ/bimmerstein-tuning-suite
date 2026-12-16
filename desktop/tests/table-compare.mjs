import assert from "node:assert/strict";
import {mkdtempDisposable,writeFile,readFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(3500);
  const cell=page.getByTestId("cell-0-1");
  async function compare(name){
    await page.locator(".frame.active").getByRole("button",{name:"Compare ▾"}).click();
    await page.getByRole(["Show Changes","Percent","Absolute"].includes(name)?"menuitemcheckbox":"menuitem",{name,exact:true}).click();
  }
  const key=name=>page.keyboard.press(name);
  const delta=async text=>page.locator('[data-testid="cell-0-1"][title*="'+text+'"]').waitFor();
  await cell.click();
  await compare("Show Changes");
  await delta("Δ 0");
  await key("PageUp");
  await delta("+0.75");
  await compare("Percent");
  await delta("+8.3333%");
  await key("Control+z");
  await delta("0%");
  await compare("Absolute");
  await compare("Compare To Table…");
  const picker=page.getByRole("dialog");
  const list=picker.getByRole("listbox");
  assert.match(await picker.innerText(),/this BIN or another open BIN/);
  await list.selectOption("1:0");
  await picker.getByRole("button",{name:"OK",exact:true}).click();
  await delta("-59.25");
  assert.equal(await page.locator(".frame").count(),1);
  await page.getByTestId("table-1-0").click();
  await cell.filter({hasText:"50.25"}).click();
  await key("PageUp");
  await cell.filter({hasText:"51.00"}).waitFor();
  await page.getByTestId("table-0-0").click();
  await delta("-60");
  await compare("Clear overlay");
  assert.equal(await cell.getAttribute("title"),"-9 deg · raw 20");
  await page.getByTestId("table-1-0").click();
  await cell.filter({hasText:"51.00"}).waitFor();
  await key("Control+z");
  await cell.filter({hasText:"50.25"}).waitFor();
  console.log("Revert, percent and live cross-ROM comparisons passed.");
});

// Compare a table that was never opened in a different section of the same file.
await using dir=await mkdtempDisposable(join(results,"Compare sections "));
const defs=["whole.xml","cal.xml"].map(name=>join(dir.path,name));
const bin=join(dir.path,"Two sections.bin");
const bytes=Buffer.alloc(0x40000);
bytes.write("OK",0x14010);
bytes.set([4,8],0x14020);
bytes.set([2,0],0x20000);
await writeFile(bin,bytes);
for(const [index,path] of defs.entries()){
  const full=index===0;
  await writeFile(path,`<rom><romid><xmlid>DUAL</xmlid><submodel>MS41.1</submodel>
    <internalidstring>OK</internalidstring><internalidaddress>${full?"14010":"10"}</internalidaddress>
    <filesize>${full?"256kb":"24kb"}</filesize></romid>
    <table type="1D" sizex="2" category="Fuel" name="Shared" storageaddress="${full?"20000":"20"}"/>
    ${full?'<table type="1D" name="Smaller" storageaddress="20005"/>':""}</rom>`);
}
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:defs}));
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cell=page.getByTestId("cell-0-0");
  const second=page.getByTestId("cell-0-1");
  await page.getByRole("navigation",{name:"Open ROMs"}).getByRole("searchbox").fill("Shared");
  await page.getByTestId("table-0-0").click();
  await cell.filter({hasText:"4"}).waitFor();
  async function compare(name){
    await page.locator(".frame.active").getByRole("button",{name:"Compare ▾"}).click();
    await page.getByRole(["Show Changes","Percent","Absolute"].includes(name)?"menuitemcheckbox":"menuitem",{name,exact:true}).click();
  }
  await compare("Compare To Table…");
  const dialog=page.getByRole("dialog");
  const list=dialog.getByRole("listbox");
  const smaller=list.locator("option").filter({hasText:"Smaller"});
  assert.ok(await smaller.isDisabled());
  const all=dialog.getByRole("checkbox",{name:"Show all shapes"});
  await all.check();
  assert.ok(await smaller.isEnabled());
  await all.uncheck();
  await list.selectOption("0:1");
  await page.screenshot({path:join(results,"section-picker-"+scale+".png")});
  await dialog.getByRole("button",{name:"OK",exact:true}).click();
  await page.locator('[data-testid="cell-0-0"][title*="Δ +2"]').waitFor();
  await compare("Percent");
  assert.match(await cell.getAttribute("title"),/\+100%/);
  assert.match(await second.getAttribute("title"),/From zero/);
  assert.match(await second.getAttribute("style"),/repeating-linear-gradient/);
  await page.screenshot({path:join(results,"section-delta-"+scale+".png")});
  await compare("Compare To Table…");
  await all.check();
  await list.selectOption("0:2");
  await dialog.getByRole("button",{name:"OK",exact:true}).click();
  await page.locator('[data-testid="cell-0-1"][title*="No matching cell"]').waitFor();
  assert.match(await second.getAttribute("aria-label"),/No matching cell/);
  await second.click();
  await page.getByText(/No matching cell/).first().waitFor();
  assert.equal(await page.locator(".frame").count(),1);
  console.log("Cross-section picker, shape filter and zero reference passed.");
},["--open",bin],dir.path);
assert.deepEqual(await readFile(bin),bytes);
