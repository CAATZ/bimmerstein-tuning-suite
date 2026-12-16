import assert from "node:assert/strict";
import {runPilot} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  await page.getByTestId("table-2-0").click();
  await page.keyboard.press("Control+Shift+m");
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const cell=studio.getByTestId("analysis-0");
  const button=name=>studio.getByRole("button",{name,exact:true});
  for(const edited of [false,true]){
    await button("Preview").click();
    await studio.getByRole("grid",{name:"Result"}).waitFor();
    if(edited){
      for(const value of ["5","0"]){
        await cell.dblclick();
        await studio.getByLabel("Local cell").fill(value);
        await studio.getByLabel("Local cell").press("Enter");
        await cell.filter({hasText:value+".00"}).waitFor();
      }
    }
    await studio.getByRole("status").filter({hasText:"Matches the table"}).waitFor();
    await button("Cancel").click();
    await studio.waitFor({state:"hidden"});
    await page.getByTestId("cell-0-0").click();
    await page.keyboard.press("Control+Shift+m");
  }
  await cell.dblclick();
  const input=studio.getByLabel("Local cell");
  await input.fill("5");
  await input.press("Enter");
  await cell.filter({hasText:"5.00"}).waitFor();
  const plot=studio.getByLabel("Plot",{exact:true});
  await plot.selectOption("Surface");
  const surface=studio.getByTestId("plot");
  const camera=await surface.getAttribute("data-camera");
  await surface.press("+");
  assert.notEqual(await surface.getAttribute("data-camera"),camera);
  await plot.selectOption("Grid");
  await cell.filter({hasText:"5.00"}).waitFor();
  const close=()=>page.evaluate(()=>window.dispatchEvent(new Event("requestclose")));
  await close();
  await page.getByRole("button",{name:"Keep editing",exact:true}).click();
  await cell.filter({hasText:"5.00"}).waitFor();
  await studio.getByRole("button",{name:"Undo",exact:true}).click();
  await cell.filter({hasText:"0.00"}).waitFor();
  await studio.getByRole("button",{name:"Redo",exact:true}).click();
  await close();
  await page.getByRole("button",{name:"Discard local work"}).click();
  await page.waitForEvent("close").catch(e=>{if(!page.isClosed())throw e;});
});

// The native close event can arrive in the same frame as a clean Studio close.
await runPilot(async page=>{
  await page.keyboard.press("Control+Shift+m");
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const closed=page.waitForEvent("close",{timeout:4500});
  await studio.evaluate(dialog=>{
    dialog.close();
    window.dispatchEvent(new Event("requestclose"));
  });
  await closed;
});
console.log("Studio shutdown protects local work and handles immediate editor close.");
