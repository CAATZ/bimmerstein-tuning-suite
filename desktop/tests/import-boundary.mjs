import assert from "node:assert/strict";
import {mkdir, mkdtempDisposable, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results, runPilot, scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"import edge "));
const [definition,main,other]=["maps.xml","main.bin","donor.bin"].map(name=>join(dir.path,name));
await writeFile(definition,`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring></romid>
  <table name="Map" type="3D" sizex="3" sizey="2" storageaddress="10">
    <table type="X Axis" name="Speed" storageaddress="20"/>
    <table type="Y Axis" name="Load" storageaddress="25"/>
  </table>
  <table name="Small" type="3D" sizex="2" sizey="2" storageaddress="30">
    <table type="X Axis" name="Speed" storageaddress="40"/>
    <table type="Y Axis" name="Load" storageaddress="45"/>
  </table>
  <table name="Pressure" type="3D" sizex="2" sizey="2" storageaddress="34">
    <scaling expression="x" units="kPa" format="0.00"/>
    <table type="X Axis" name="Speed" storageaddress="40"/>
    <table type="Y Axis" name="Load" storageaddress="45"/>
  </table></rom>`);
const image=Buffer.alloc(0x50);
image.write("OK");
// The first held value already equals its destination and is absent from changes.
image.set([1,2,20,4,5,6],0x10);
image.set([10,15,25],0x20);
image.set([1,3],0x25);
await writeFile(main,image);
image.set([10,20,30,40],0x30);
image.set([10,20],0x40);
image.set([1,3],0x45);
await writeFile(other,image);

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const button=name=>page.getByRole("button",{name,exact:true});
  await page.getByTestId("rom-0").waitFor({state:"attached"});
  if(await button("ROMs").isVisible())await button("ROMs").click();
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Map");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-1-2").click();
  await button("Edit menu").click();
  await button("Import into active table…").click();
  const dialog=page.getByRole("dialog",{name:"Review import"});
  await dialog.getByRole("searchbox").fill("Small");
  await dialog.getByLabel("Import mode").selectOption("resample");
  await dialog.getByText(/2 held at the edge/).waitFor();
  const second=dialog.locator("tbody td").nth(1);
  assert.equal(Number(await second.innerText()),20);
  assert.equal(await second.getAttribute("title"),"20","Donor X=20 must describe the original reading");
  assert.equal(await second.evaluate(el=>getComputedStyle(el).userSelect),"text");
  const held=dialog.getByRole("cell",{name:/held at/i});
  assert.equal(await held.count(),0);
  await dialog.getByRole("button",{name:"Result",exact:true}).click();
  assert.equal(Number(await second.innerText()),15);
  assert.match(await second.getAttribute("title"),/Resampled donor 15 /);
  assert.deepEqual(await held.allTextContents(),["20.00","40.00"]);
  assert.equal(await dialog.locator("td.changed").count(),5);
  await held.first().focus();
  await dialog.getByRole("status").filter({hasText:/X 25.*20/}).waitFor();
  await page.keyboard.press("ArrowDown");
  assert.ok(await held.last().evaluate(el=>el===document.activeElement));
  await dialog.screenshot({path:join(results,"import-boundary-"+scale+".png")});
  await dialog.getByRole("button",{name:"Difference",exact:true}).click();
  assert.equal(await held.count(),2);
  await dialog.getByLabel("Selected cells only").check();
  await dialog.getByText(/1 held at the edge/).waitFor();
  assert.equal(await held.count(),1);
  assert.equal(await held.first().textContent(),"+34");
  await dialog.getByRole("button",{name:"Donor",exact:true}).click();
  await dialog.getByRole("searchbox").fill("Pressure");
  await dialog.getByText(/data units differ/).waitFor();
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:460,height:320,deviceScaleFactor:scale,mobile:false});
  await dialog.getByText("kPa",{exact:true}).waitFor();
  assert.ok(await dialog.getByRole("button",{name:"Apply import"}).isDisabled());
  await dialog.getByRole("button",{name:"Current",exact:true}).click();
  await dialog.getByText("raw value",{exact:true}).waitFor();
  await dialog.getByRole("button",{name:"Cancel",exact:true}).click();
},["--def",definition,"--open",main,"--open",other]);
