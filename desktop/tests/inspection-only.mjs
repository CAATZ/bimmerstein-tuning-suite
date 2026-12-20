import {mkdtempDisposable,writeFile,readFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Read only "));
const def=join(dir.path,"test.xml"),path=join(dir.path,"test.bin");
const data=Buffer.alloc(64);
data.write("OK");
data[8]=12;
await writeFile(path,data);
await writeFile(def,`<rom><romid><xmlid>UNIT</xmlid><internalidaddress>0</internalidaddress>
<internalidstring>OK</internalidstring><filesize>64</filesize></romid>
<checksum type="vendor"/>
<table name="Value" category="Demo" type="1D" storageaddress="08"><scaling expression="x*2" format="0"/></table>
</rom>`);
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  await page.getByRole("searchbox").fill("Value");
  await page.getByTestId("table-0-0").click();
  const cell=page.getByTestId("cell-0-0");
  await cell.filter({hasText:"24"}).waitFor();
  await cell.press("PageUp");
  assert.equal((await cell.innerText()).trim(),"24");
  assert.ok(await page.getByRole("button",{name:"Save",exact:true}).isDisabled());
  await page.getByRole("button",{name:"File menu"}).click();
  for(const name of ["Save","Save As…","Save Copy As…","Save All"]){
    assert.ok(await page.locator(".menubar .panel").getByTitle(name,{exact:true}).isDisabled());
  }
  await page.keyboard.press("Escape");
  await page.keyboard.press("Control+s");
  assert.deepEqual(await readFile(path),data);
  console.log("Unsupported checksum opens for inspection only and cannot save.");
},["--def",def,"--open",path],dir.path);
