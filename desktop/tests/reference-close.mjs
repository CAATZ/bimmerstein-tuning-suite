import assert from "node:assert/strict";
import {mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Reference close "));
const def=join(dir.path,"example.xdf"),bin=join(dir.path,"example.bin");
const bytes=Buffer.alloc(65536);
bytes.write("430069",8);
bytes.write("111430",32);
bytes[42]=42;
await writeFile(bin,bytes);
await writeFile(def,`<XDFFORMAT>
  <XDFHEADER><deftitle>MS430069</deftitle><REGION type="0xFFFFFFFF" size="65536"/></XDFHEADER>
  <XDFCONSTANT><title>Gain</title><EMBEDDEDDATA mmedaddress="42" mmedelementsizebits="8"/>
    <MATH equation="X"><VAR id="X"/></MATH></XDFCONSTANT>
</XDFFORMAT>`);
await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const cell=page.getByTestId("cell-0-0");
  await cell.press("PageUp");
  await cell.filter({hasText:"43.00"}).waitFor();
  await page.keyboard.press("Control+q");
  const dialog=page.getByRole("dialog",{name:"Unsaved changes"});
  await dialog.getByText(/temporary/i).first().waitFor();
  assert.equal(await dialog.getByRole("checkbox").count(),0);
  assert.equal(await dialog.getByRole("button",{name:/Save selected/}).count(),0);
  await dialog.getByRole("button",{name:"Keep editing"}).click();
  await cell.filter({hasText:"43.00"}).waitFor();
  await page.keyboard.press("Control+z");
  await cell.filter({hasText:"42.00"}).waitFor();
},["--inspect",def,bin,"Gain"]);
assert.deepEqual(await readFile(bin),bytes);
