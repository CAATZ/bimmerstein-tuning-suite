import assert from "node:assert/strict";
import {mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Byte edit "));
const def=join(dir.path,"values.xml"),bin=join(dir.path,"values.bin");
const bytes=Buffer.alloc(0x6000);
bytes.write("OK");
bytes[4]=38;
bytes[5]=7;
await writeFile(bin,bytes);
await writeFile(def,`<rom><romid><xmlid>VALUES</xmlid><internalidaddress>0</internalidaddress>
<internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
<table name="Byte 4" type="2D" sizex="1" storageaddress="4"/>
<table name="Signed gain" type="1D" storagetype="int8" storageaddress="5"/>
<table name="Word" type="1D" storagetype="uint16" endian="little" storageaddress="6"/>
<table name="Counts" type="2D" sizex="2" storagetype="uint32" endian="big" storageaddress="8"/>
</rom>`);
await writeFile(join(dir.path,"settings.json"),JSON.stringify({editor:{layout:"Studio"},definitions:[def]}));
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1600,height:900,deviceScaleFactor:scale,mobile:false});
  const errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  const active=page.locator(".frame.active");
  const cell=page.getByTestId("cell-0-0");
  const key=k=>page.keyboard.press(k);
  async function open(name){
    await page.getByRole("searchbox").fill(name);
    await page.locator("nav .entry").getByText(name,{exact:true}).click();
    await active.getByRole("grid",{name:new RegExp("^"+name)}).waitFor();
  }
  const button=(root,name)=>root.getByRole("button",{name,exact:true});
  const waitValue=expected=>cell.filter({hasText:new RegExp("^\\s*"+expected+"(\\.0+)?\\s*$")}).waitFor();
  await open("Byte 4");
  await cell.click();
  await button(active,"Curve").click();
  await page.getByTestId("chart-window").waitFor();
  await cell.dblclick();
  await cell.locator("input").fill("39");
  await key("Control+F4");
  await active.locator("td input").waitFor();
  await key("Enter");
  await waitValue(39);
  await key("Control+z");
  await waitValue(38);
  assert.deepEqual(errors,[]);
  const dialog=page.getByRole("dialog",{name:"Bits and hex"});
  const hex=dialog.getByLabel("Hexadecimal"),binary=dialog.getByLabel("Binary");
  async function edit(){
    await button(active,"Bits / Hex…").click();
    await dialog.waitFor();
  }
  async function apply(expected){
    await button(dialog,"Apply").click();
    await dialog.waitFor({state:"hidden"});
    await waitValue(expected);
  }
  await edit();
  assert.equal(await hex.inputValue(),"26");
  assert.equal(await binary.inputValue(),"00100110");
  await button(dialog,"Bit 0").click();
  assert.equal(await hex.inputValue(),"27");
  await page.evaluate(()=>window.dispatchEvent(new Event("requestclose")));
  await dialog.getByText(/Apply or cancel/).waitFor();
  assert.equal(await hex.inputValue(),"27");
  await hex.fill("100");
  assert.ok(await button(dialog,"Apply").isDisabled());
  await key("Escape");
  await waitValue(38);
  await edit();
  await binary.fill("10000001");
  await apply(129);
  await open("Signed gain");
  await edit();
  await hex.fill("0xFF");
  await apply(-1);
  await open("Word");
  await edit();
  await hex.fill("BEEF");
  await apply(48879);
  await open("Counts");
  await page.getByTestId("cell-0-1").click({button:"right"});
  await page.getByRole("menuitem",{name:"Bits / Hex…"}).click();
  await button(dialog,"Bit 31").click();
  assert.equal(await hex.inputValue(),"80000000");
  await button(dialog,"Apply").click();
  await page.getByTestId("cell-0-1").filter({hasText:"2147483648"}).waitFor();
  assert.deepEqual(errors,[]);
  const dirty=page.getByTestId("rom-0").getByTitle("Unsaved changes");
  await dirty.waitFor();
  await key("Control+s");
  await dirty.waitFor({state:"hidden"});
  await page.locator('main[aria-busy="false"]').waitFor();
},["--open",bin],dir.path);
bytes[4]=129;bytes[5]=255;bytes.writeUInt16LE(0xbeef,6);bytes.writeUInt32BE(0x80000000,12);
assert.deepEqual(await readFile(bin),bytes);
console.log("Curve to grid draft, Undo, binary, hex, signed and both byte orders of integer edits passed.");
