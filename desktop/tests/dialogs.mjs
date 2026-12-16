import assert from "node:assert/strict";
import {mkdir, mkdtempDisposable, readFile, rename, rmdir, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results, runPilot, scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"dialog navigation "));
const file=name=>join(dir.path,name);
const definitions=["01","02"].map(n=>file("calibration-revision-000"+n+".xml"));
const tableCount=32;
const tables=Array.from({length:tableCount},(_,i)=>
  '<table type="1D" name="Gain '+i+'" category="Trims" storageaddress="'+(i+2).toString(16)+'"/>').join("");
for(const [i,path] of definitions.entries()){
  await writeFile(path,'<rom><romid><xmlid>CHOICE'+i+'</xmlid><internalidaddress>0</internalidaddress>'+
    '<internalidstring>OK</internalidstring><filesize>64</filesize></romid>'+tables+'</rom>');
}
const profile=file("settings.json"), bin=file("Mismatch.bin");
await writeFile(profile,JSON.stringify({definitions}));
await writeFile(bin,Buffer.alloc(64));
await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const press=key=>page.keyboard.press(key);
  const button=name=>page.getByRole("button",{name,exact:true});
  const dialog=name=>page.getByRole("dialog",{name});
  const focused=el=>el.evaluate(node=>node===document.activeElement);
  const capture=name=>page.screenshot({path:join(results,name+"-"+scale+".png")});
  const picker=dialog("No matching definition");
  await picker.waitFor();
  assert.equal(await button("Load as selected definition").isDisabled(),true);
  await press("End");
  await picker.getByRole("option",{selected:true,name:/CHOICE1/}).waitFor();
  await press("Enter");
  await page.getByTestId("rom-0").waitFor();
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:460,height:320,deviceScaleFactor:scale,mobile:false});
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  await button("File menu").click();
  await button("Definition Manager…").click();
  const manager=dialog("Definition Manager");
  await manager.locator("[role=option]:focus").waitFor();
  await press("ArrowDown");
  assert.ok(await focused(manager.getByRole("option",{selected:true,name:/00002/})));
  await press("Tab");
  assert.ok(await focused(button("Add…")));
  await press("Shift+Tab");
  await press("Home");
  assert.ok(await focused(manager.getByRole("option",{selected:true,name:/00001/})));
  await capture("definition-keyboard");
  await press("Escape");
  assert.ok(await focused(button("File menu")));

  await press("Control+k");
  const jump=dialog("Go to Table");
  const input=jump.getByRole("combobox");
  await input.waitFor();
  assert.equal(await input.getAttribute("placeholder"),"Go to Table…");
  const close=jump.getByRole("button",{name:"Close",exact:true});
  // Reopen in the same turn so the first native close event is still queued.
  const options=jump.getByRole("option");
  assert.equal(await options.count(),tableCount);
  await close.evaluate(button=>{
    const dialog=button.closest("dialog");
    const closed=new Promise(resolve=>dialog.addEventListener("close",()=>resolve(),{once:true}));
    button.click();
    window.dispatchEvent(new KeyboardEvent("keydown",{key:"k",ctrlKey:true,cancelable:true}));
    return closed;
  });
  assert.ok(await focused(input));
  assert.equal(await options.count(),tableCount,"A delayed close must not clear the reopened list");
  await close.click();
  await jump.waitFor({state:"hidden"});
  assert.ok(await focused(button("File menu")));
  await press("Control+k");
  await input.waitFor();
  for(let i=0;i<12;i++)await press("ArrowDown");
  const list=jump.getByRole("listbox");
  assert.ok(await list.evaluate(node=>node.scrollTop>0));
  await input.fill("gain");
  assert.equal(await list.evaluate(node=>node.scrollTop),0);
  assert.equal(await input.getAttribute("aria-activedescendant"),"jump-0");
  await capture("table-jump");
  await press("Escape");

  // A temporary directory in place of settings.json reproduces a failed replacement.
  await button("Settings").click();
  const settings=dialog("Settings");
  await settings.getByLabel("Theme").selectOption({label:"Light"});
  const font=settings.getByLabel("Base Value Font Size");
  await font.fill("17");
  await font.hover();
  await page.mouse.wheel(0,-120);
  await page.waitForTimeout(100);
  assert.equal(await font.inputValue(),"17","Scrolling should not change the focused numeric field");
  await font.press("ArrowUp");
  assert.equal(await font.inputValue(),"18");
  await font.press("ArrowDown");
  await rename(profile,file("original.json"));
  await mkdir(profile);
  await button("OK").click();
  await settings.getByRole("alert").filter({hasText:"Could not save preferences"}).waitFor();
  assert.equal(await page.locator(".editor.light").count(),0);
  assert.equal(await font.inputValue(),"17");
  await capture("settings-retry");
  await rmdir(profile);
  await rename(file("original.json"),profile);
  await button("OK").click();
  await settings.waitFor({state:"hidden"});
  assert.equal(await page.locator(".editor.light").count(),1);
  assert.ok(await focused(button("Settings")));
},["--open",bin],dir.path);
const saved=JSON.parse(await readFile(profile,"utf8"));
assert.equal(saved.editor.fontSize,17);
assert.deepEqual(saved.definitions,definitions);
assert.deepEqual(await readFile(bin),Buffer.alloc(64));
console.log("Keyboard selection, focus return, refilter scroll and settings save failure/retry passed.");
