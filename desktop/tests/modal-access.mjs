import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

// Native speech is checked separately. Keep the warning and a safe first
// action available to the screen reader before the user presses Tab.
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cell=page.getByTestId("cell-0-0");
  await cell.press("PageUp");
  await cell.filter({hasText:"-15.75"}).waitFor();
  const dialog=page.getByRole("dialog",{name:"Unsaved changes"});
  const keep=dialog.getByRole("button",{name:"Keep editing"});
  const file=dialog.getByRole("checkbox",{name:"cal1.bin"});
  for(const cancel of ["Escape","Enter"]){
    await page.keyboard.press("Control+q");
    await dialog.waitFor();
    assert.ok(await keep.evaluate(el=>el===document.activeElement),"Keep editing must receive initial focus");
    assert.equal(await dialog.evaluate(el=>document.getElementById(el.getAttribute("aria-describedby"))?.textContent),
      "Save changes before closing?");
    await page.keyboard.press("Shift+Tab");
    assert.ok(await file.evaluate(el=>el===document.activeElement));
    assert.ok(await file.isChecked());
    await page.keyboard.press("Tab");
    await page.keyboard.press(cancel);
    await dialog.waitFor({state:"hidden"});
    assert.ok(await cell.evaluate(el=>el===document.activeElement));
    assert.equal(await cell.innerText(),"-15.75");
  }
  await page.keyboard.press("Control+z");
  await cell.filter({hasText:"-16.50"}).waitFor();
});

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const settings=page.getByRole("button",{name:"Settings",exact:true});
  const cdp=await page.context().newCDPSession(page);
  for(const [width,height] of [[1000,700],[460,320]]) {
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await settings.click();
    const dialog=page.getByRole("dialog",{name:"Settings"});
    const primary=dialog.locator("button.primary:visible");
    assert.equal(await primary.innerText(),"OK");
    await dialog.getByLabel("Base Value Font Size").fill("16");
    for(const b of await dialog.locator(".actions button").all()){
      const box=await b.boundingBox();
      assert.ok(box.height>=28 && box.y+box.height<=height && box.x+box.width<=width);
    }
    await page.screenshot({path:join(results,"modal-"+width+"-"+scale+".png")});
    await page.keyboard.press("Escape");
    await dialog.waitFor({state:"hidden"});
    assert.ok(await settings.evaluate(el=>el===document.activeElement));
  }
});
