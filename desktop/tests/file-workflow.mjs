import {mkdir,mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"File workflow "));
const paths=["east","west"].map(p=>join(dir.path,p,"tune.bin"));
const def=join(dir.path,"index.xml");
await writeFile(def,'<rom><romid><xmlid>DEMO</xmlid><internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>8</filesize></romid><table type="1D" name="Gain" description="Mixture adjust" category="Trims" storageaddress="02"/></rom>');
for(const [i,p] of paths.entries()){
  await mkdir(join(p,".."));
  await writeFile(p,"OK"+i+"12345");
}
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:[def]}));
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const button=name=>page.getByRole("button",{name,exact:true});
  const id=n=>page.getByTestId(n);
  const menu=async n=>{await button("File menu").click();await page.locator(".menubar .panel").getByRole("button",{name:n,exact:true}).click();};
  await id("rom-1").filter({hasText:"R2"}).waitFor();
  const tree=page.getByRole("navigation",{name:"Open ROMs"});
  await tree.getByRole("searchbox").fill("Mixture adjust");
  await id("table-0-0").click();
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"49"}).waitFor();
  await id("table-1-0").click();
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"50"}).waitFor();
  await menu("Save All");
  await page.getByRole("status").filter({hasText:"Saved 2 ROMs"}).waitFor();
  assert.equal(await readFile(paths[0],"utf8"),"OK112345");
  assert.equal(await readFile(paths[1],"utf8"),"OK212345");
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"51"}).waitFor();
  await id("rom-0").click();
  await writeFile(paths[1],"OK612345");
  await menu("Save All");
  await page.locator(".disk-notice").waitFor();
  assert.equal(await readFile(paths[1],"utf8"),"OK612345");
  await page.evaluate(()=>window.dispatchEvent(new Event("focus")));
  await page.locator(".disk-notice").getByText(/changed on disk/).waitFor();
  await page.screenshot({path:join(results,"ux-"+scale+"-files.png")});
  await button("Reload changed ROM").click();
  await button("Discard and reload").click();
  await id("cell-0-0").filter({hasText:"54"}).waitFor();
  assert.equal(await page.locator(".frame").count(),2);
  await id("rom-0").click();
  await page.keyboard.press("Control+w");
  await id("rom-0").filter({hasText:"R2"}).waitFor();
  await menu("Reopen closed ROM");
  await id("rom-1").filter({hasText:"R3"}).waitFor();
  await id("table-1-0").click();
  await id("cell-0-0").press("PageUp");
  await id("cell-0-0").filter({hasText:"50"}).waitFor();
  await page.keyboard.press("Control+w");
  await button("Save and close ROM").click();
  await id("rom-1").waitFor({state:"detached"});
  assert.equal(await readFile(paths[0],"utf8"),"OK212345");
  console.log("Duplicate basenames, description search, Save All, disk warning, layout-preserving reload, stable IDs, reopen and Save on close passed.");
},paths.flatMap(file=>["--open",file]),dir.path);
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const welcome=page.getByRole("region",{name:"Welcome"});
  await welcome.getByText("Recent files").waitFor();
  await page.screenshot({path:join(results,"ux-"+scale+"-welcome.png")});
  await welcome.getByRole("button",{name:/east/}).click();
  await page.getByTestId("rom-0").waitFor();
  console.log("Recent file reopened from welcome after restart.");
},[],dir.path);

// Closing with one unchecked draft must not validate, commit or write that ROM.
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cell=page.getByTestId("cell-0-0");
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Gain");
  await page.getByTestId("table-0-0").click();
  await cell.press("PageUp");
  await cell.filter({hasText:"51"}).waitFor();
  await page.getByTestId("table-1-0").click();
  await cell.dblclick();
  const draft=cell.locator("input");
  await draft.fill("invalid");
  await draft.press("Control+q");
  const close=page.getByRole("dialog",{name:"Unsaved changes"});
  const checks=close.getByRole("checkbox");
  await checks.nth(1).uncheck();
  await close.getByText("Closing discards unchecked changes.").waitFor();
  await close.getByRole("button",{name:"Keep editing"}).click();
  assert.equal(await draft.inputValue(),"invalid");
  await draft.press("Control+q");
  await checks.nth(1).uncheck();
  const closed=page.waitForEvent("close");
  await close.getByRole("button",{name:"Save selected and close"}).click();
  await closed;
},paths.flatMap(file=>["--open",file]),dir.path);
assert.equal(await readFile(paths[0],"utf8"),"OK312345");
assert.equal(await readFile(paths[1],"utf8"),"OK612345");
console.log("Keep editing and save-on-close preserved the unchecked ROM.");

// A failed batch can leave the selected save target and the visible draft on
// different ROMs. A manual retry must recheck the selected file only.
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Gain");
  const cell=page.getByTestId("cell-0-0");
  await page.getByTestId("table-0-0").click();
  await cell.press("PageUp");
  await cell.filter({hasText:"52"}).waitFor();
  await page.getByTestId("table-1-0").click();
  await cell.dblclick();
  const field=cell.locator("input");
  await field.fill("invalid");
  await writeFile(paths[0],"OK912345");
  await field.press("Control+q");
  const prompt=page.getByRole("dialog",{name:"Unsaved changes"});
  await prompt.getByRole("checkbox").nth(1).uncheck();
  await prompt.getByRole("button",{name:"Save selected and close"}).click();
  const recover=page.getByRole("button",{name:"Save copy…"});
  await recover.waitFor();
  const status=page.getByRole("status").filter({hasText:/Save failed\. File changed on disk/});
  for(const text of ["invalid","60"]){
    await field.fill(text);
    await page.getByRole("button",{name:"Save",exact:true}).click();
    await status.waitFor();
    await page.getByRole("button",{name:"Save",exact:true}).and(page.locator(":enabled")).waitFor();
    assert.equal(await field.inputValue(),text);
  }
  await field.press("Escape");
  await cell.filter({hasText:"54"}).waitFor();
  await page.keyboard.press("Control+q");
  const closed=page.waitForEvent("close");
  await prompt.getByRole("button",{name:"Discard and close",exact:true}).click();
  await closed;
},paths.flatMap(file=>["--open",file]),dir.path);
assert.equal(await readFile(paths[0],"utf8"),"OK912345");
assert.equal(await readFile(paths[1],"utf8"),"OK612345");
