import assert from "node:assert/strict";
import {mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Flags "));
const def=join(dir.path,"flags.xml"), bin=join(dir.path,"flags.bin");
const bytes=Buffer.alloc(0x10000);
bytes.write("OK");
bytes.writeUInt16BE(0x8020,0x20);
await writeFile(bin,bytes);
await writeFile(def,`<rom><romid><xmlid>FLAGS</xmlid><internalidaddress>0</internalidaddress>
<internalidstring>OK</internalidstring><filesize>64kb</filesize></romid>
<table name="Options" category="Switches" type="BitwiseSwitch" storageaddress="20" storagetype="uint16" endian="big">
  <bit name="Low" position="1"/><bit name="High" position="15"/>
</table></rom>`);
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:[def]}));
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const tree=page.getByRole("navigation",{name:"Open ROMs"});
  await tree.getByRole("searchbox").fill("Options");
  await tree.getByTestId("table-0-0").click();
  assert.equal(await tree.locator(".entry").count(),1);
  const low=page.getByRole("checkbox",{name:/Low.*bit 1/});
  const high=page.getByRole("checkbox",{name:/High.*bit 15/});
  const key=name=>page.keyboard.press(name);
  const state=async (a,b)=>{
    await page.locator(".choices input:enabled").first().waitFor();
    assert.equal(await low.isChecked(),a);
    assert.equal(await high.isChecked(),b);
  };
  await state(false,true);
  const word=page.getByTestId("flag-word");
  assert.ok(await word.isHidden());
  await page.getByText("Raw bytes and bits",{exact:true}).click();
  await word.getByText("0x8020",{exact:true}).waitFor();
  assert.match(await word.innerText(),/Matches disk/);
  assert.equal(await word.locator("[data-bit]").count(),16);
  assert.equal(await word.locator("[data-bit='5']").textContent(),"1");
  await high.click();
  await state(false,false);
  const inspector=page.locator("aside").filter({hasText:"Cell Inspector"});
  const field=async(name,expected)=>{
    const value=inspector.getByText(name,{exact:true}).locator("xpath=following-sibling::dd[1]");
    assert.equal(await value.innerText(),expected);
  };
  await field("Raw word","0x0020");
  await field("Word address","0x0020");
  await field("File offset","0x0020");
  await field("Width","16 bits");
  await field("Endian","big");
  await field("Bit 15","Byte 0x0020 · mask 0x80");
  await tree.getByTitle("Unsaved changes").first().waitFor();
  await low.click();
  await state(true,false);
  await field("Bit 1","Byte 0x0021 · mask 0x02");
  await word.getByText("0x0022",{exact:true}).waitFor();
  assert.match(await word.innerText(),/Disk 0x8020/);
  assert.equal(await word.locator("[data-bit].changed").count(),2);
  await key("Control+z");
  await state(false,false);
  await key("Control+y");
  await state(true,false);
  await key("Control+Shift+z");
  await state(false,true);
  await low.click();
  await high.click();
  await key("Control+s");
  await page.getByRole("status").filter({hasText:"Saved"}).waitFor();
  console.log("Grouped switches, per-bit Undo/Redo, mask-preserving Save and group revert passed.");
},["--open",bin],dir.path);
bytes.writeUInt16BE(0x0022,0x20);
assert.deepEqual(await readFile(bin),bytes);
