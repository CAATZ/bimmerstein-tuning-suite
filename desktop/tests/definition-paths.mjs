import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"definition paths "));
const definitions=[];
for(const name of ["Current","Archived"]){
  const folder=join(dir.path,name,"Library");
  await mkdir(folder,{recursive:true});
  const file=join(folder,"maps.xml");
  await writeFile(file,`<rom><romid><xmlid>${name}</xmlid><internalidaddress>0</internalidaddress>
    <internalidstring>OK</internalidstring><filesize>8</filesize></romid>
    <table type="1D" name="Gain" storageaddress="02"/></rom>`);
  definitions.push(file);
}
const image=join(dir.path,"sample.bin");
await writeFile(image,Buffer.from("OK123456"));
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions}));
await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  // The ROM tree is collapsed at high DPI. The file is loaded once its row exists.
  await page.getByTestId("rom-0").waitFor({state:"attached"});
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:460,height:320,deviceScaleFactor:scale,mobile:false});
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  const button=name=>page.getByRole("button",{name,exact:true});
  await button("File menu").click();
  await button("Definition Manager…").click();
  const manager=page.getByRole("dialog",{name:"Definition Manager"});
  const items=manager.getByRole("option");
  await manager.locator("[role=option]:focus").waitFor();
  assert.match(await items.first().innerText(),/Current/);
  assert.match(await items.last().innerText(),/Archived/);
  assert.ok(!(await items.first().innerText()).includes(dir.path));
  const path=manager.getByLabel("Selected definition path");
  assert.equal(await path.inputValue(),definitions[0]);
  await page.keyboard.press("ArrowDown");
  assert.equal(await path.inputValue(),definitions[1]);
  await button("Move up").press("Enter");
  await manager.locator("[role=option]:focus").waitFor();
  assert.match(await items.first().innerText(),/Archived/);
  assert.equal(await path.inputValue(),definitions[1]);
  await path.press("Control+a");
  assert.ok(await path.evaluate(el=>el.selectionStart===0 && el.selectionEnd===el.value.length));
  assert.ok(await manager.evaluate(el=>el.clientWidth>=el.scrollWidth-1));
  await manager.screenshot({path:join(results,"definition-paths-"+scale+".png")});
  await button("Cancel").click();
},["--open",image],dir.path);
