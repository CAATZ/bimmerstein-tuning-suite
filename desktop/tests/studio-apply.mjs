import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot} from "./pilot.mjs";

// Apply two edits in one Studio session, with an unchanged Apply between them.
await runPilot(async(page,dir)=>{
  page.setDefaultTimeout(4000);
  const file=join(dir,"cal1.bin"), original=await readFile(file);
  assert.equal(original.length,0x6000);
  assert.deepEqual([...original.subarray(0x140,0x144)],[10,20,30,40]);
  assert.deepEqual([...original.subarray(0x200,0x202)],[50,60]);
  assert.deepEqual([...original.subarray(0x210,0x212)],[1,2]);
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  const cell=i=>studio.getByTestId("analysis-"+i);
  const key=name=>page.keyboard.press(name);
  const opener=page.getByTestId("cell-0-1");
  async function expand(){
    await cell(0).press("Control+a");
    await button("Expand to Full Grid").click();
    await studio.getByRole("grid",{name:"Result"}).waitFor();
    assert.ok(await button("Undo").isDisabled() && await button("Redo").isDisabled());
  }
  async function edit(i,draft,stored){
    await cell(i).dblclick();
    const input=studio.getByLabel("Local cell");
    await input.fill(draft);
    await input.press("Enter");
    await cell(i).filter({hasText:stored}).waitFor();
  }
  let disk=original;
  async function apply(expected){
    await button("Apply to table").click();
    const source=studio.getByRole("grid",{name:"Source"});
    await source.locator("td:focus").waitFor();
    assert.deepEqual((await source.getByRole("gridcell").allInnerTexts()).map(Number),expected);
    assert.equal(await source.locator("td[data-change]").count(),0);
    assert.equal(await source.locator('td[aria-selected="true"]').count(),0);
    for(const name of ["Undo","Redo","Result","Difference","Apply to table"]){
      assert.ok(await button(name).isDisabled(),name+" should be disabled after Apply");
    }
    assert.deepEqual(await readFile(file),disk);
  }
  await opener.click();
  await key("Control+Shift+m");
  await studio.getByRole("button",{name:"Resample axes",exact:true}).click();
  await expand();
  await edit(0,"-12.1","-12.00");
  await apply([-12,-9,-1.5,6]);
  await expand();
  await apply([-12,-9,-1.5,6]);
  await expand();
  await edit(3,"9","9.00");
  // Save the first applied change while retaining a second local Result.
  await key("Control+s");
  await studio.getByRole("status").filter({hasText:"Saved"}).waitFor();
  disk=Buffer.from(original);
  disk[0x140]=16;
  assert.deepEqual(await readFile(file),disk);
  await key("Control+z");
  await cell(3).filter({hasText:"6.00"}).waitFor();
  await key("Control+y");
  await cell(3).filter({hasText:"9.00"}).waitFor();
  await apply([-12,-9,-1.5,9]);
  await key("Control+z");
  assert.equal(await cell(3).innerText(),"9.00");
  await key("Escape");
  await studio.waitFor({state:"hidden"});
  await opener.and(page.locator(":focus")).waitFor();

  async function table(first,last){
    await page.getByTestId("cell-0-0").filter({hasText:first}).waitFor();
    await page.getByTestId("cell-1-1").filter({hasText:last}).waitFor();
  }
  await table("-12.00","9.00");
  await key("Control+z");
  await table("-12.00","6.00");
  await key("Control+z");
  await table("-16.50","6.00");
  await key("Control+y");
  await table("-12.00","6.00");
  await key("Control+y");
  await table("-12.00","9.00");
  await key("Control+s");
  await page.getByRole("status").filter({hasText:"Saved"}).waitFor();
  const saved=Buffer.from(original);
  saved.set([16,20,30,44],0x140);
  assert.deepEqual(await readFile(file),saved);
  await key("F5");
  await page.getByRole("status").filter({hasText:"Reopened"}).waitFor();
  await table("-12.00","9.00");
  assert.equal(await page.locator(".frame .changed").count(),0);
  console.log("Map Studio Source refresh, unchanged Apply, two editor Undo steps and Save/reopen passed.");
});
