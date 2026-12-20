import assert from "node:assert/strict";
import {mkdir, mkdtempDisposable, readFile, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results, runPilot, scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"limited donor "));
const [definition,main,other]=["maps.xml","main.bin","donor.bin"].map(name=>join(dir.path,name));
await writeFile(definition,`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring></romid>
  <table name="Map" type="2D" sizex="3" storageaddress="10">
    <scaling expression="x" units="kg/hr" format="0.00"/>
    <table type="X Axis" name="Speed" storageaddress="20"/>
  </table>
  <table name="Larger" type="2D" sizex="4" storageaddress="30">
    <scaling expression="x*2" units="kg/h" format="0.00"/>
    <table type="X Axis" name="Speed" storageaddress="40"/>
  </table></rom>`);
const image=Buffer.alloc(0x50);
image.write("OK");
image.set([255,2,3],0x10);
image.set([5,20,30],0x20);
const donor=Buffer.from(image);
donor.set([160,100,150,190],0x30);
donor.set([10,20,30,40],0x40);
await writeFile(main,image);
await writeFile(other,donor);
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await resize(1000,700);
  const button=name=>page.getByRole("button",{name,exact:true});
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Map");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-2").click();
  await button("Edit menu").click();
  await button("Import into active table…").click();
  const dialog=page.getByRole("dialog",{name:"Review import"});
  await dialog.getByRole("searchbox").fill("Larger");
  await dialog.getByText(/donor is larger/).waitFor();
  assert.ok(await button("Apply import").isDisabled());
  await dialog.getByLabel("Import mode").selectOption("resample");
  await dialog.getByRole("status").filter({hasText:/2 limited.*320.*255/}).waitFor();
  await button("Next limited cell").click();
  const marked=dialog.getByRole("cell",{name:/limited/i});
  await marked.first().waitFor();
  assert.equal(await marked.count(),2);
  assert.match(await marked.first().getAttribute("title"),/Held at donor edge.*Limited/);
  assert.ok(await marked.first().evaluate(el=>el===document.activeElement));
  await page.keyboard.press("ArrowRight");
  assert.ok(await marked.last().evaluate(el=>el===document.activeElement));
  await dialog.getByRole("status").filter({hasText:/R1 C3.*300.*255/}).waitFor();
  assert.deepEqual((await dialog.locator("tbody td").allTextContents()).map(Number),[255,200,255]);
  await dialog.screenshot({path:join(results,"import-limits-"+scale+".png")});
  await button("Difference").click();
  assert.equal(await marked.count(),2);
  await dialog.getByLabel("Selected cells only").check();
  await dialog.getByText(/1 limited/).waitFor();
  assert.equal(await marked.count(),1);
  await dialog.getByLabel("Selected cells only").uncheck();
  await button("Import 2 with limits").waitFor();
  await resize(460,320);
  await button("Previous limited cell").click();
  assert.ok(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth+1&&el.scrollHeight<=el.clientHeight+1));
  await dialog.screenshot({path:join(results,"import-limits-narrow-"+scale+".png")});
  await button("Import 2 with limits").click();
  const last=page.getByTestId("cell-0-2");
  await last.filter({hasText:"255"}).waitFor();
  await last.press("Control+z");
  await last.filter({hasText:"3"}).waitFor();
  assert.equal(await page.locator("td.changed").count(),0);
},["--def",definition,"--open",main,"--open",other]);
assert.deepEqual(await readFile(main),image);
assert.deepEqual(await readFile(other),donor);
