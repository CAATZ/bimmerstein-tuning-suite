import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"Grid precision "));
const def=join(dir.path,"scale.xml"),bin=join(dir.path,"example.bin");
const map=(name,unit,xUnit,address)=>`<table name="${name}" category="Tuning" type="3D" storageaddress="${address}" sizex="2" sizey="2">
  <scaling expression="x*0.1" format="0" units="${unit}"/>
  <table type="X Axis" name="Input" storageaddress="10"><scaling expression="x*0.1" format="0.00" units="${xUnit}"/></table>
  <table type="Y Axis" name="Trim" storageaddress="12"><scaling expression="x*0.1-0.1" format="0" units="ms"/></table>
</table>`;
await writeFile(def,`<rom><romid><xmlid>PRECISION</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring><filesize>64</filesize></romid>
  ${map("Signal","kg/h","V","20")}${map("Other","kPa","V","24")}${map("Wrong X","kg/h","bar","28")}
  ${map("Alias","kg/hr [Limit = 4096]","V","2C")}
</rom>`);
const bytes=Buffer.alloc(64);
bytes.write("OK");
bytes.set([3,47,0,2],0x10);
bytes.set([1,2,3,4],0x20);
await writeFile(bin,bytes);
await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const id=n=>page.getByTestId(n);
  const first=id("cell-0-0"),second=id("cell-0-1");
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Signal");
  await id("table-0-0").click();
  await first.filter({hasText:"0.1"}).waitFor();
  for(const [name,text] of [["x-0","0.30"],["x-1","4.70"],["y-0","-0.1"],["y-1","0.1"]]){
    assert.equal(await id(name).innerText(),text);
    assert.ok((await id(name).getAttribute("aria-label")).includes(text));
  }
  const copy=el=>el.evaluate(node=>{
    const data=new DataTransfer();
    node.dispatchEvent(new ClipboardEvent("copy",{clipboardData:data,bubbles:true,cancelable:true}));
    return data.getData("text/plain");
  });
  const paste=text=>first.evaluate((node,text)=>{
    const data=new DataTransfer();
    data.setData("text/plain",text);
    node.dispatchEvent(new ClipboardEvent("paste",{clipboardData:data,bubbles:true,cancelable:true}));
  },text);
  const scale=page.getByRole("combobox",{name:"Scale",exact:true});
  await second.click();
  const scaled=await copy(second);
  assert.equal(scaled,"[Selection3D]\n0.2");
  await scale.selectOption({label:"Raw value"});
  const grid=page.locator(".frame.active");
  async function checkRange(text){
    const header=grid.locator(".axis.top");
    assert.ok((await header.getAttribute("title")).includes(text));
    // Narrow frames keep the full range in the Inspector and header tooltip.
    if(await header.locator("small").isVisible())assert.ok((await header.innerText()).includes(text));
    await page.locator("aside").getByText(text,{exact:true}).waitFor();
  }
  await grid.locator(".axis.top").getByText("Input (raw)",{exact:true}).waitFor();
  assert.equal(await grid.locator(".axis.vertical").innerText(),"Trim (raw)");
  await checkRange("0 … 255 raw");
  await second.click();
  const raw=await copy(second);
  assert.equal(raw,"[RawSelection3D]\n2");
  await first.click();
  await paste(scaled);
  await first.filter({hasText:/^\s*2\s*$/}).waitFor();
  await page.keyboard.press("Control+z");
  await first.filter({hasText:/^\s*1\s*$/}).waitFor();
  await scale.selectOption({index:0});
  await grid.locator(".axis.top").getByText("Input (V)",{exact:true}).waitFor();
  await checkRange("0 … 25.5 kg/h");
  await first.click();
  await paste(raw);
  await first.filter({hasText:"0.2"}).waitFor();
  await page.keyboard.press("Control+z");
  await first.filter({hasText:"0.1"}).waitFor();
  await first.dblclick();
  await first.locator("input").fill("0");
  await first.locator("input").press("Enter");
  await first.filter({hasText:"0.0"}).waitFor();
  await page.keyboard.press("Control+z");
  await first.filter({hasText:"0.1"}).waitFor();
  // The XML specifies whole numbers. Pasting an explicit zero must still
  // replace the existing fractional value, even from untagged spreadsheet text.
  await paste("0\t0");
  await first.filter({hasText:"0.0"}).waitFor();
  await second.filter({hasText:"0.0"}).waitFor();
  await page.keyboard.press("Control+z");
  await first.filter({hasText:"0.1"}).waitFor();
  await second.filter({hasText:"0.2"}).waitFor();
  const compare=async name=>{
    await page.locator(".frame.active").getByRole("button",{name:"Compare ▾"}).click();
    await page.getByRole("menuitem",{name:"Compare To Table…"}).click();
    const dialog=page.getByRole("dialog",{name:"Compare to table"});
    await dialog.getByRole("listbox").selectOption({label:name});
    await dialog.getByRole("button",{name:"OK",exact:true}).click();
  };
  await compare("Alias");
  await page.locator('[data-testid="cell-0-0"][title*="Δ +0.1"]').waitFor();
  for(const name of ["Other","Wrong X"]){
    await compare(name);
    await page.locator('[data-testid="cell-0-0"][title*="'+name+'"][title*="Units differ"]').waitFor();
    await page.locator(".axis.top").filter({hasText:"Units differ"}).waitFor();
    const title=await first.getAttribute("title");
    assert.ok(title.includes(name) && title.includes("Units differ") && !title.includes("Δ"));
  }
  await id("surface-toggle").click();
  const chart=id("chart-window");
  const layer=chart.getByLabel("Reference layer");
  await layer.waitFor({state:"attached"});
  if(await layer.isHidden())await chart.getByRole("button",{name:"View options",exact:true}).click();
  await layer.waitFor();
  assert.equal(await layer.locator('option[value="Source delta"]').count(),0);
},["--def",def,"--open",bin],dir.path);
assert.deepEqual(await readFile(bin),bytes);
console.log("Fractional grid, calibrated and raw copy/paste, typed zero and comparison units passed.");
