import assert from "node:assert/strict";
import { mkdir, mkdtempDisposable, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { runPilot, results, scale } from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"editor preferences "));
const profile=join(dir.path,"settings.json");
const bad="invalid JSON";
await writeFile(profile,bad);
const launch=fn=>runPilot(async page=>{
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1000,height:700,deviceScaleFactor:scale,mobile:false});
  await fn(page);
},["--demo"],dir.path);
await launch(async page=>{
  page.setDefaultTimeout(3200);
  const button=name=>page.getByRole("button",{name,exact:true});
  await page.keyboard.press("Control+k");
  const jump=page.getByRole("dialog",{name:"Go to Table"});
  await jump.getByRole("combobox").fill("mfcv");
  await page.keyboard.press("Enter");
  await page.locator(".frame.active .caption").filter({hasText:"Curve"}).waitFor();
  await page.keyboard.press("Control+k");
  await jump.getByRole("combobox").fill("igtn");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.locator(".frame.active").filter({hasText:"cal1b.bin"}).waitFor();
  await page.getByTestId("cell-0-1").filter({hasText:"50.25"}).waitFor();
  assert.equal(await readFile(profile,"utf8"),bad);
  assert.equal(await readFile(join(dir.path,"settings.unreadable.json"),"utf8"),bad);
  await page.getByTestId("cell-0-0").click({button:"right"});
  const pop=page.getByRole("menu");
  await pop.getByText("Copy Table",{exact:true}).waitFor();
  await page.keyboard.press("Escape");
  assert.equal(await pop.count(),0);
  await page.keyboard.press("PageUp");
  await page.getByTestId("cell-0-0").filter({hasNotText:"-16.50"}).waitFor();
  await page.keyboard.press("Control+Shift+z");
  await page.getByTestId("cell-0-0").filter({hasText:"-16.50"}).waitFor();
  // Use the real keyboard handler and Tauri transport, isolating the final OS clipboard call.
  await page.evaluate(()=>{
    let text="";
    Object.defineProperty(navigator,"clipboard",{value:{
      readText:async()=>text,writeText:async value=>{text=value;}
    }});
  });
  await page.keyboard.press("Control+Shift+c");
  await page.getByRole("status").filter({hasText:"Copied table"}).waitFor();
  const full=await page.evaluate(()=>navigator.clipboard.readText());
  assert.equal(full,"[Table3D]\n\t1600\t1920\n1\t-16.50\t50.25\n2\t-1.50\t6.00");
  await page.getByTestId("cell-0-0").click();
  await page.keyboard.press("Shift+ArrowRight");
  await page.evaluate(()=>navigator.clipboard.writeText("6.00\t3.00"));
  await page.getByTestId("cell-0-1").click({button:"right"});
  await page.getByRole("menuitem",{name:/^Paste/}).click();
  await page.getByTestId("cell-0-0").filter({hasText:"6.00"}).waitFor();
  assert.equal(await page.getByTestId("cell-0-1").innerText(),"3.00");
  await page.keyboard.press("Control+z");
  await page.getByTestId("cell-0-1").filter({hasText:"50.25"}).waitFor();
  await page.getByLabel("Maximum user level").selectOption({label:"4"});
  await button("Settings").click();
  const dialog=page.getByRole("dialog");
  await dialog.getByLabel("Table Density").selectOption({label:"Compact"});
  await dialog.getByLabel("Base Value Font Size").fill("14");
  await dialog.getByLabel("Theme").selectOption({label:"Light"});
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:480,height:320,deviceScaleFactor:scale,mobile:false});
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  await page.screenshot({path:join(results,"settings-"+scale+".png")});
  await button("OK").click();
  await page.waitForFunction(()=>!!document.querySelector(".editor.light.compact"));
});
await launch(async page=>{
  assert.ok(await page.locator(".editor.light.compact").count());
  assert.equal(await page.locator("footer select option:checked").innerText(),"4");
  await page.getByRole("button",{name:"Settings",exact:true}).click();
  assert.equal(await page.getByLabel("Base Value Font Size").inputValue(),"14");
  await page.getByLabel("Base Value Font Size").fill("10");
  await page.keyboard.press("Escape");
});
const saved=JSON.parse(await readFile(profile,"utf8"));
assert.equal(saved.editor.fontSize,14);
assert.equal(saved.editor.level,4);
console.log("Fuzzy navigation across ROMs, right-click, Undo All, isolated settings recovery, persistence and Cancel passed.");
