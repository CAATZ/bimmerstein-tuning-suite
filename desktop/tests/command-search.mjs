import {runPilot,scale,results} from "./pilot.mjs";
import {join} from "node:path";
import assert from "node:assert/strict";

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const key=k=>page.keyboard.press(k);
  const dialog=page.getByRole("dialog");
  const shot=name=>page.screenshot({path:join(results,"commands-"+scale+"-"+name+".png")});
  async function search(term){
    await key("Control+p");
    await page.getByLabel("Find a command").fill(term);
  }
  // A fresh table has a keyboard cursor before any selection is painted.
  await search("edit selection");
  assert.equal(await dialog.getByText("Edit · Edit selection…",{exact:true}).isEnabled(),true);
  await key("Enter");
  await dialog.getByLabel("Operation").waitFor();
  await key("Escape");
  await key("Alt+v");
  await page.locator(".menubar .panel").getByText("Cell Inspector").waitFor();
  await key("Escape");
  await search("save");
  await dialog.getByText("File · Save Copy As…").waitFor();
  await key("ArrowDown");await key("ArrowDown");
  assert.ok(await page.evaluate(()=>document.activeElement.textContent.includes("Save As")));
  await shot("list");
  await key("Escape");
  await page.getByTestId("cell-0-0").click();
  await key("Control+a");
  await search("smooth");
  await key("Enter");
  assert.equal(await dialog.getByLabel("Operation").inputValue(),"smooth");
  await key("Escape");
  await search("appearance");
  await key("Enter");
  assert.equal(await dialog.getByLabel("Window layout").inputValue(),"Automatic");
  await dialog.getByLabel("Window layout").selectOption("Stacked");
  await dialog.getByLabel("Color table values").uncheck();
  await shot("settings");
  await dialog.getByRole("button",{name:"OK"}).click();
  await dialog.waitFor({state:"hidden"});
  await search("settings");
  await key("Enter");
  assert.equal(await dialog.getByLabel("Window layout").inputValue(),"Stacked");
  assert.ok(!await dialog.getByLabel("Color table values").isChecked());
  await key("Escape");
  await key("F1");
  await dialog.getByText(/Shift\+I/).waitFor();
  await dialog.getByRole("button",{name:"User Manual"}).click();
  assert.ok(await dialog.getByRole("region",{name:"Manual topics"}).evaluate(el=>getComputedStyle(el).display==="block"));
  await dialog.getByLabel("Search manual").fill("revert");
  assert.ok(await dialog.locator("p").count()>0);
  await shot("manual");
  await dialog.getByLabel("Search manual").fill("nothing-should-match");
  await dialog.getByText("No matching topics").waitFor();
  await key("Escape");
  // The host queues dropped paths separately. A drop while a modal is open
  // must wait for the user to finish before prompting for a definition.
  await key("F1");
  await dialog.getByText(/Shift\+I/).waitFor();
  await page.evaluate(()=>window.dispatchEvent(new Event("romdrop")));
  assert.equal(await page.locator("dialog[open]").count(),1);
  await key("Escape");
  await page.getByRole("dialog",{name:"Definition Manager"}).waitFor();
  await key("Escape");
  const closed=page.waitForEvent("close");
  await key("Control+q").catch(e=>{if(!page.isClosed())throw e;});
  await closed;
  console.log("Keyboard menu entry, full command search, math presets, workspace settings and searchable help passed.");
});
