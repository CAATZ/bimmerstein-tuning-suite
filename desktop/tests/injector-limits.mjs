import {mkdtempDisposable,writeFile,readFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Injector "));
const def=join(dir.path,"test.xml"),path=join(dir.path,"test.bin");
const data=Buffer.alloc(64);
data.write("OK");
data[8]=120;
await writeFile(path,data);
await writeFile(def,`<rom><romid><xmlid>UNIT</xmlid><internalidaddress>0</internalidaddress>
<internalidstring>OK</internalidstring><filesize>64</filesize></romid>
<table name="Fuel constant" category="Demo" type="1D" storageaddress="08">
<scaling units="cc/min" expression="x" to_byte="x" format="0"/></table>
</rom>`);
await writeFile(join(dir.path,"settings.json"),JSON.stringify({editor:{fontSize:14,appearance:"Light"}}));
await runPilot(async page=>{
  page.setDefaultTimeout(5500);
  await page.getByRole("searchbox").fill("Fuel constant");
  await page.getByTestId("table-0-0").click();
  const cell=page.getByTestId("cell-0-0");
  await cell.filter({hasText:"120"}).waitFor();
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(5500);
  const app=logger.getByTestId("logger");
  const click=name=>app.getByRole("button",{name,exact:true}).click();
  const rows=["Time (s),P18,P12,P8,P2,P11,P58,E2,P21,E218,E23",
    ...Array.from({length:10},(_,i)=>[i*10,1.4,30,2000,90,26,14,(i+1)*0.11,i+2,1,20].join(","))];
  await app.getByTestId("open-csv").setInputFiles({name:"injector.csv",mimeType:"text/csv",buffer:Buffer.from(rows.join("\n"))});
  await app.getByText("0 / 10 samples",{exact:true}).waitFor();
  await click("Review");
  await click("Full recording");
  await app.getByText("10 rows",{exact:true}).waitFor();
  await click("Analyze selection…");
  await app.getByRole("dialog",{name:"Analyze selection"}).getByRole("button",{name:"Injector",exact:true}).click();
  await click("Analyze");
  await click("Review in editor");
  const dialog=page.getByRole("dialog",{name:"Review correction"});
  await dialog.getByRole("combobox").selectOption("flow");
  await dialog.getByRole("button",{name:"Preview for this role"}).click();
  const apply=dialog.getByRole("button",{name:"Apply correction"});
  const accept=dialog.getByRole("checkbox",{name:/I accept the stored injector/});
  await accept.waitFor();
  assert.ok(await apply.isDisabled());
  await dialog.locator("tr.limited").filter({hasText:"255"}).waitFor();
  await page.screenshot({path:join(results,"limited-injector.png"),scale:"css"});
  await accept.check();
  await apply.click();
  await cell.filter({hasText:"255"}).waitFor();
  await page.keyboard.press("Control+z");
  await cell.filter({hasText:"120"}).waitFor();
  assert.deepEqual(await readFile(path),data);
  console.log("Custom injector role, limited-value consent, Apply and Undo passed.");
},["--def",def,"--open",path],dir.path);
