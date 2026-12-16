import assert from "node:assert/strict";
import { mkdir, mkdtempDisposable, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, scale } from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir = await mkdtempDisposable(join(results,"Compare images "));
const def = join(dir.path,"tables.xml");
const files = ["left","right"].map(side=>join(dir.path,side,"test.bin"));
const rom = id => `<rom><romid><xmlid>${id}</xmlid><internalidaddress>241</internalidaddress>
  <internalidstring>${id}</internalidstring><filesize>24kb</filesize></romid>
  <table name="Ignition" type="1D" storageaddress="141"/>
  <table name="Shared" type="1D" storageaddress="143"/>
  ${id === "LEFT" ? '<table name="Extra" type="1D" storageaddress="145"/>' : ""}</rom>`;
await writeFile(def,`<roms>${rom("LEFT")}${rom("RITE")}</roms>`);
const bytes = ["LEFT","RITE"].map((id,i)=>{
  const image=Buffer.alloc(0x6000);
  image.write(id,0x241);
  image[0x141]=17+i;
  if(i)image.fill(0xAB,0x300,0x37E); // Three differences spill onto page two.
  return image;
});
for(const [i,side] of ["left","right"].entries()){
  await mkdir(join(dir.path,side));
  await writeFile(files[i],bytes[i]);
}

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await resize(1280,740);
  await page.getByTestId("rom-1").waitFor();
  const open=async()=>{
    await page.getByRole("button",{name:"Compare menu",exact:true}).click();
    await page.getByRole("button",{name:"Compare BINs…",exact:true}).click();
  };
  await open();
  const dialog=page.getByRole("dialog",{name:"Compare BINs"});
  const left=dialog.getByLabel("Left ROM");
  const right=dialog.getByLabel("Right ROM");
  const list=dialog.getByRole("region",{name:"Table comparison"});
  const compare=dialog.getByRole("button",{name:"Compare",exact:true});
  await dialog.getByText("1 equal, 1 different, 1 left only, 0 right only").waitFor();
  await dialog.getByText(/First at 0x0141/).waitFor();
  assert.deepEqual(await left.locator("option").allTextContents(),["left","right"].map((side,i)=>join(side,"test.bin")+" · R"+(i+1)));
  assert.equal(await left.getAttribute("title"),files[0]);
  assert.equal(await right.getAttribute("title"),files[1]);
  assert.deepEqual(await list.locator(".parameter span").allTextContents(),["≠ Ignition","? Extra","= Shared"]);
  await list.getByText("Left only").waitFor();
  const by=dialog.getByLabel("Compare by");
  await by.selectOption("Bytes");
  await list.getByText("0x0141").waitFor();
  assert.deepEqual(await list.locator("tbody tr").first().locator("td").allTextContents(),["0x0141","0x11","0x12"]);
  await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{writeText:async text=>window.copied=text}}));
  const menu=dialog.getByRole("menu");
  const offset=list.locator("tbody td").first();
  await offset.click({button:"right"});
  await menu.waitFor();
  await page.screenshot({path:join(results,`byte-copy-${scale}.png`)});
  assert.deepEqual(await menu.locator("button span").allTextContents(),["Copy cell","Copy row","Copy page"]);
  await menu.getByText("Copy row").click();
  assert.equal(await page.evaluate(()=>window.copied),"0x0141\t0x11\t0x12");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Shift+F10");
  await menu.getByText("Copy cell").click();
  assert.equal(await page.evaluate(()=>window.copied),"0x11");
  await dialog.getByRole("button",{name:"Next page"}).click();
  await list.getByText("0x037B").click({button:"right"});
  await menu.getByText("Copy page").click();
  assert.equal(await page.evaluate(()=>window.copied),"File offset\tLeft\tRight\n0x037B\t0x00\t0xAB\n0x037C\t0x00\t0xAB\n0x037D\t0x00\t0xAB");
  await by.selectOption("Parameters");
  await page.screenshot({path:join(results,`compare-images-${scale}.png`)});
  await left.selectOption("1");
  const status=dialog.getByRole("status");
  assert.match(await status.innerText(),/Same BIN selected on both sides/);
  assert.equal(await list.innerText(),"");
  assert.equal(await dialog.getByText(/First at/).count(),0);
  await compare.click();
  await dialog.getByText("2 equal, 0 different, 0 left only, 0 right only").waitFor();
  assert.match(await status.innerText(),/Same BIN selected on both sides/);
  await by.selectOption("Bytes");
  await list.getByText("Identical bytes").click({button:"right"});
  assert.equal(await menu.count(),0);
  await right.selectOption("0");
  assert.doesNotMatch(await status.innerText(),/Same BIN selected on both sides/);
  assert.equal(await list.innerText(),"");
  await compare.click();
  await dialog.getByText("1 equal, 1 different, 0 left only, 1 right only").waitFor();
  await resize(460,320);
  await page.evaluate(()=>document.documentElement.style.fontSize="18px");
  await dialog.getByRole("button",{name:"Close"}).waitFor();
  assert.ok(await dialog.evaluate(el=>el.scrollHeight<=el.clientHeight+1),"Keep Close in view");
  assert.ok(await dialog.getByRole("status").evaluate(el=>el.scrollHeight<=el.clientHeight+1),
    "Show the comparison counts and offsets together");
  await page.screenshot({path:join(results,`compare-images-narrow-${scale}.png`)});
  assert.ok(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth));
  await dialog.getByRole("button",{name:"Close",exact:true}).click();
  await page.evaluate(()=>document.documentElement.style.fontSize="14px");
  await resize(1280,740);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Ignition");
  await page.getByTestId("table-0-0").click();
  const cell=page.getByTestId("cell-0-0");
  await cell.filter({hasText:"17"}).waitFor();
  await cell.press("PageUp");
  await cell.filter({hasText:"18"}).waitFor();
  await open();
  await dialog.getByText("2 equal, 0 different, 1 left only, 0 right only").waitFor();
  await dialog.getByText(/First at 0x0241/).waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({state:"hidden"});
  await cell.press("Control+z");
  await cell.filter({hasText:"17"}).waitFor();
  await open();
  await list.getByText("≠ Ignition").click();
  const reverse=page.getByRole("button",{name:"Reverse pair"});
  await reverse.waitFor();
  await reverse.click();
  await cell.filter({hasText:"18"}).waitFor();
  assert.equal(await page.locator(".frame").count(),2);
},["--def",def,"--open",files[0],"--open",files[1]]);
for(const [i,file] of files.entries()) assert.deepEqual(await readFile(file),bytes[i]);
console.log("Image comparison, duplicate names, both selectors, missing tables, unsaved edits and narrow layout passed.");
