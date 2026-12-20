import assert from "node:assert/strict";
import {runPilot,selectDemo} from "./pilot.mjs";

// Exercise the fallback on a current WebView2 without changing the system
// runtime. This does not establish compatibility with a legacy OS or driver.
await runPilot(async editor=>{
  const next=editor.context().waitForEvent("page",{timeout:10000});
  await editor.getByRole("button",{name:"Logger",exact:true}).click();
  const logger=await next;
  logger.setDefaultTimeout(6500);
  const button=name=>logger.getByRole("button",{name,exact:true});
  await button("More sources").waitFor();
  await logger.addInitScript(()=>{
    delete HTMLElement.prototype.showPopover;
    delete HTMLElement.prototype.hidePopover;
  });
  await logger.reload();
  const source=button("More sources");
  await source.focus();
  await logger.keyboard.press("Enter");
  await logger.locator("dialog#sources[open]").waitFor();
  await logger.keyboard.press("Escape");
  await logger.locator("#sources").waitFor({state:"hidden"});
  assert.ok(await source.evaluate(el=>el===document.activeElement));
  await selectDemo(logger);
  await button("Recording options").click();
  await logger.locator("#log-name").fill("Sample");
  await logger.keyboard.press("F1");
  await button("Close recording options").click();
  await button("Record demo").waitFor();
  await button("Dyno").click();
  for (const [name,id] of [["Runs","dyno-runs"],["Reference","dyno-reference"]]) {
    await button(name).click();
    const menu=logger.locator("#"+id);
    await menu.waitFor();
    assert.ok(await menu.evaluate(el=>{
      const box=el.getBoundingClientRect();
      return box.left>=0 && box.right<=innerWidth && box.top>=0 && box.bottom<=innerHeight;
    }));
    await logger.keyboard.press("Escape");
    await menu.waitFor({state:"hidden"});
  }
  console.log("Logger, recording and Dyno dialogs passed without native popovers.");
});
