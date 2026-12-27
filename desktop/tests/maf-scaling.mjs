import assert from "node:assert/strict";
import {mkdtempDisposable, readFile, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results, runPilot, scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"MAF scaling "));
const def=join(dir.path,"sample.xml"), bin=join(dir.path,"sample.bin");
const bytes=Buffer.alloc(0x6000);
bytes.write("OK");
for(let i=0;i<256;i++)bytes.writeUInt16LE(4*i,0x100+2*i);
// A separate folded map with three digits before the decimal and a 0.0625 step.
for(let i=0;i<256;i++)bytes.writeUInt16LE(40*i,0x400+2*i);
bytes.writeUInt16LE(9509,0x400+2*235);
await writeFile(bin,bytes);
const map=(name,address)=>`<table name="${name}" category="Fuel" type="3D" storageaddress="${address}"
  storagetype="uint16" endian="little" sizex="16" sizey="16">
  <scaling units="kg/hr" expression="x*0.0625" to_byte="x/0.0625" format="0.00"/></table>`;
await writeFile(def,`<roms><rom><romid><xmlid>TRANSFER</xmlid><submodel>MS41.1</submodel>
<internalidaddress>0</internalidaddress><internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
${map("MAF (2048 kg/hr Mode) (EDIT)","100")}
<table name="MAF Mode - 2048 kg/hr" type="Switch" category="Fuel" storageaddress="80">
  <state name="Disabled" data="00"/><state name="Enabled" data="01"/></table>
${map("Manual","400")}
${map("Manual grams","700").replace('units="kg/hr"','units="g/s"')}
${map("Manual unknown","A00").replace('units="kg/hr"','units="?!"')}
${map("Locked transfer","C00").replace('<table ','<table locked="true" ')}</rom></roms>`);
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:[def]}));
await writeFile(join(dir.path,"maf-transfer-functions.json"),JSON.stringify({catalog_version:"v1",
  records:[{id:"constant",display_name:"Constant",default_tube_diameter_in:3,flow_values_kg_per_hr:Array(256).fill(36)}]}));

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1000,height:700,deviceScaleFactor:scale,mobile:false});
  const studio=page.getByRole("dialog",{name:"Map Studio"});
  const button=name=>studio.getByRole("button",{name,exact:true});
  if(scale>1){
    await page.getByRole("button",{name:"Settings",exact:true}).click();
    const settings=page.getByRole("dialog",{name:"Settings"});
    await settings.getByLabel("Theme").selectOption({label:"Light"});
    await settings.getByRole("button",{name:"OK",exact:true}).click();
    await page.locator(".editor.light").waitFor();
  }
  async function layout(width,height){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(async()=>{
      await document.fonts.ready;
      for(let i=0;i<3;i++)await new Promise(requestAnimationFrame);
    });
    const metrics=await studio.evaluate(el=>{
      const pane=el.querySelector(".review .scroll"), table=pane.querySelector("table");
      return {width:el.offsetWidth,pane:[pane.clientWidth,pane.clientHeight],
        grid:[table.offsetWidth,table.offsetHeight],zoom:parseInt(el.querySelector('[aria-label="Reset zoom"]').textContent),
        overflow:[pane.scrollWidth-pane.clientWidth,pane.scrollHeight-pane.clientHeight]};
    });
    console.log(width,metrics);
    return metrics;
  }
  async function open(index){
    await page.getByRole("searchbox").fill(index===0?"MAF":"Manual");
    await page.getByTestId("table-0-"+index).click();
    await page.getByTestId("window-0-"+index).getByTestId("cell-0-0").click();
    await page.keyboard.press("Control+Shift+m");
    await studio.getByRole("button",{name:"MAF scaling",exact:true}).click();
    await studio.getByLabel("Pull-up (Ω)").waitFor();
  }
  await open(0);
  await studio.getByText(/MAF mode mismatch.*Disabled/).waitFor();
  assert.equal(await studio.getByLabel("ECU preset").inputValue(),"MS41");
  assert.equal(await studio.getByLabel("Pull-up (Ω)").inputValue(),"8980");
  await studio.getByLabel("Target",{exact:true}).fill("4");
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  assert.ok(await button("Apply to table").isDisabled());
  await button("Open MAF Mode Table").click();
  await page.getByRole("button",{name:"Enabled",exact:true}).click();
  await page.getByRole("button",{name:"Enabled",pressed:true,exact:true}).waitFor();

  await open(0);
  await studio.getByText(/MAF mode verified.*Enabled/).waitFor();
  const destination=studio.locator(".destination");
  const readout=studio.locator(".readout");
  assert.match(await destination.innerText(),/Destination\s*16 × 16\s*MAF \(2048 kg\/hr Mode\) \(EDIT\)/);
  assert.match(await studio.locator(".axis-units").innerText(),/Standard voltage axis/);
  await studio.getByText("4.98 V",{exact:true}).first().waitFor();
  await studio.getByLabel("Inside diameter unit").selectOption("mm");
  assert.equal(await studio.getByLabel("Target",{exact:true}).inputValue(),"76.2");
  await studio.getByLabel("Target",{exact:true}).fill("38.1");
  await studio.getByLabel("Open transfer catalog").dispatchEvent("cancel",{bubbles:true});
  assert.equal(await studio.getByLabel("Target",{exact:true}).inputValue(),"38.1");
  assert.ok(await button("MAF scaling").getAttribute("aria-pressed")==="true");
  assert.equal(await studio.getByTestId("analysis-0").innerText(),"0.0000");
  assert.equal(await studio.getByTestId("analysis-1").innerText(),"0.2500");
  const plot=studio.getByLabel("Plot",{exact:true});
  for(const [i,volts] of [[0,"0 V"],[15,"0.29 V"],[16,"0.31 V"],[255,"4.98 V"]]){
    await studio.getByTestId("analysis-"+i).click();
    assert.equal(await readout.locator(".sample-voltage").innerText(),volts);
    assert.equal(await readout.locator(".point").innerText(),"Point "+(i+1)+" / 256");
  }
  for(const i of [0,255]){
    await studio.getByTestId("analysis-"+i).click();
    for(const [slice,start,end] of (i?[["Row","4.69","4.98"],["Column","0.29","4.98"]]:[["Row","0","0.29"],["Column","0","4.69"]])){
      for(const nested of [false,true]){
        await plot.selectOption(nested?"Surface":slice);
        if(nested){
          await studio.getByLabel("Slice",{exact:true}).selectOption(slice);
          assert.equal(await plot.inputValue(),slice,"Studio has one active plot and slice selector");
        }
        assert.ok((await studio.locator("figcaption").innerText()).startsWith((i?end:start)+" V · "));
        assert.deepEqual(await studio.locator("figure .axis span").allTextContents(),[start,"Voltage (V)",end]);
      }
    }
    await plot.selectOption("Grid");
  }
  await plot.selectOption("Grid");
  for(const source of ["paste","current"]){
    await studio.getByLabel("Transfer source").selectOption(source);
    assert.equal(await studio.getByLabel("Target",{exact:true}).inputValue(),"38.1");
    assert.equal(await studio.getByLabel("Inside diameter unit").inputValue(),"mm");
  }
  await studio.getByLabel("Inside diameter unit").selectOption("in");
  assert.equal(await studio.getByLabel("Target",{exact:true}).inputValue(),"1.5");
  const multiplier=studio.getByLabel("Flow multiplier");
  await multiplier.fill("-1");
  await button("Preview").click();
  await studio.getByRole("alert").filter({hasText:"nonnegative flow multiplier"}).waitFor();
  assert.ok(await button("Apply to table").isDisabled());
  await multiplier.fill("1");
  await button("Preview").click();
  await studio.locator("button:enabled").filter({hasText:"Apply to table"}).waitFor();
  await button("Difference").click();
  await studio.getByTestId("analysis-255").click();
  await plot.selectOption("Row");
  const delta=await studio.locator("figcaption").innerText();
  await plot.selectOption("Surface");
  await studio.getByLabel("Slice",{exact:true}).selectOption("Row");
  assert.equal(await studio.locator("figcaption").innerText(),delta);
  await plot.selectOption("Grid");
  await button("Result").click();
  await studio.getByLabel("ECU preset").selectOption("MS43");
  assert.equal(await studio.getByLabel("Pull-up (Ω)").inputValue(),"4700");
  assert.ok(await button("Apply to table").isDisabled());
  await studio.getByLabel("ECU preset").selectOption("Custom");
  await studio.getByLabel("Pull-up (Ω)").fill("8980");
  await button("Preview").click();
  await button("Apply to table").click();
  const last=page.getByTestId("cell-15-15");
  await last.filter({hasText:"15.94"}).waitFor();
  await page.keyboard.press("Control+z");
  await last.filter({hasText:"63.75"}).waitFor();
  await page.keyboard.press("Control+y");
  await last.filter({hasText:"15.94"}).waitFor();
  await page.keyboard.press("Control+s");
  await page.getByRole("status").filter({hasText:"Saved"}).waitFor();
  const image=await readFile(bin);
  assert.equal(image[0x80],1);
  for(let i=0;i<256;i++)assert.equal(image.readUInt16LE(0x100+2*i),i);

  await open(2);
  await studio.getByLabel("Target",{exact:true}).fill("9");
  await button("Preview").click();
  const capped=studio.getByRole("button",{name:/^73 limited/});
  await capped.waitFor();
  assert.equal(await studio.locator("td.limited-cell").count(),73);
  assert.ok(await button("Apply to table").isEnabled());
  await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
  await page.screenshot({path:join(results,"limited-grid-"+scale+".png"),scale:"css"});
  await plot.selectOption("Transfer");
  await studio.locator("figure polyline.requested").waitFor();
  await page.screenshot({path:join(results,"limited-plot-"+scale+".png"),scale:"css"});
  await capped.click();
  await studio.getByTestId("analysis-183").filter({hasText:"4095.9375"}).waitFor();
  assert.equal(await studio.getByTestId("analysis-183").getAttribute("tabindex"),"0");
  await button("Apply to table").click();
  const limitedLast=page.getByTestId("window-0-2").getByTestId("cell-15-15");
  await limitedLast.filter({hasText:"4095.94"}).waitFor();
  await page.keyboard.press("Control+z");
  await limitedLast.filter({hasText:"637.50"}).waitFor();
  await open(2);
  const point=studio.getByTestId("analysis-235");
  await point.click();
  const wide=await layout(3440,1440);
  await page.screenshot({path:join(results,"studio-maf-wide-"+scale+".png"),scale:"css"});
  assert.ok(wide.width>=2000 && wide.width<=2200 && wide.zoom>100 && wide.zoom<=140);
  assert.deepEqual(wide.overflow,[0,0]);
  assert.ok(wide.grid[1]>wide.pane[1]*.85,"Use the available vertical space");
  assert.equal(await point.innerText(),"594.3125");
  assert.deepEqual(await readout.locator(".point,.sample-voltage,strong").allInnerTexts(),
    ["Point 236 / 256","4.59 V","594.3125 kg/hr"]);
  assert.ok(!(await readout.innerText()).includes("4.98 V"),"The endpoint is separate from the active sample");
  assert.match(await destination.innerText(),/Destination\s*16 × 16\s*Manual/);
  for(const format of ["Linear","Folded","Grid"]){
    await plot.selectOption(format);
    await page.waitForFunction(()=> {
      const cell=document.querySelector('[data-testid="analysis-235"]'),r=cell.getBoundingClientRect();
      return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===cell;
    });
    assert.equal(await point.getAttribute("tabindex"),"0");
    assert.equal(await readout.locator(".sample-voltage").innerText(),"4.59 V");
    assert.equal(await studio.locator("th.crosshair").count(),format==="Linear"?1:2);
    assert.equal(await studio.locator("thead th.crosshair").innerText(),format==="Linear"?"4.590":"0.210");
  }
  await button("Maximize Studio").click();
  assert.equal((await layout(3440,1440)).zoom,140);
  await button("Restore Studio").click();
  for(const [width,height] of [[1920,1080],[1366,768]]){
    assert.deepEqual((await layout(width,height)).overflow,[0,0]);
  }
  assert.deepEqual(await layout(3440,1440),wide);
  await layout(1000,700);
  await button("Cancel").click();
  assert.deepEqual(await readFile(bin),image);
  for(const source of ["paste","record:constant"]){
    await open(3);
    await studio.getByLabel("Transfer source").selectOption(source);
    if(source==="paste")await studio.getByLabel("Flow in kg/hr").fill(Array(256).fill(36).join(" "));
    await studio.getByText("Source kg/hr → target g/s",{exact:true}).waitFor();
    await button("Preview").click();
    await studio.getByTestId("analysis-255").filter({hasText:"10.0000"}).waitFor();
    await button("Difference").click();
    await studio.getByLabel("Difference baseline").selectOption("source");
    assert.equal(Number(await studio.getByTestId("analysis-0").innerText()),0);
    await button("Apply to table").click();
    const changed=page.getByTestId("window-0-3").getByTestId("cell-15-15");
    await changed.filter({hasText:"10.00"}).waitFor();
    await page.keyboard.press("Control+z");
    await changed.filter({hasText:"0.00"}).waitFor();
  }
  await open(4);
  await studio.getByLabel("Transfer source").selectOption("record:constant");
  assert.ok(await button("Preview").isDisabled());
  await studio.getByLabel("Destination flow unit").selectOption("g/s");
  await button("Preview").click();
  await studio.getByTestId("analysis-0").filter({hasText:"10.0000"}).waitFor();
  await studio.getByTestId("analysis-0").click({button:"right"});
  const menu=studio.getByRole("menu");
  await menu.getByRole("menuitem",{name:"Manage transfers"}).waitFor();
  assert.equal(await menu.getByRole("menuitem",{name:/Paste|Undo|Edit value/}).count(),0);
  await page.keyboard.press("Escape");
  await button("Cancel").click();
  await page.getByRole("searchbox").fill("Locked transfer");
  await page.getByTestId("table-0-5").click();
  await page.getByTestId("window-0-5").getByTestId("cell-0-0").click();
  await page.keyboard.press("Control+Shift+m");
  await studio.locator('table[aria-readonly="true"]').waitFor();
  await studio.getByTestId("analysis-0").click({button:"right"});
  await menu.getByRole("menuitem",{name:"Copy table"}).waitFor();
  assert.equal(await menu.getByRole("menuitem",{name:/Paste|Undo|Edit value|Adjust|Manage transfers/}).count(),0);
  await page.keyboard.press("Escape");
  await button("Cancel").click();
  assert.deepEqual(await readFile(bin),image);
  console.log("MAF mode, preset, voltage headers, manual destination and 256 saved words passed.");
},["--open",bin],dir.path);

// Combining a full and partial definition decorates both MAF table names.
const dual=join(dir.path,"dual.bin"), whole=join(dir.path,"full.xml");
const full=Buffer.alloc(0x40000);
bytes.copy(full,0x14000);
await writeFile(dual,full);
await writeFile(whole,`<rom><romid><xmlid>TRANSFER</xmlid><submodel>MS41.1</submodel>
<internalidaddress>14000</internalidaddress><internalidstring>OK</internalidstring><filesize>256kb</filesize></romid>
<table type="1D" name="Full only" category="Fuel" storageaddress="20000"/></rom>`);
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:[whole,def]}));
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const studio=page.getByRole("dialog",{name:"Map Studio"});
  const button=name=>studio.getByRole("button",{name,exact:true});
  await page.getByRole("searchbox").fill("MAF");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("window-0-0").getByTestId("cell-0-0").click();
  await page.keyboard.press("Control+Shift+m");
  await button("MAF scaling").click();
  await studio.getByText(/MAF mode mismatch.*Disabled/).waitFor();
  assert.match(await studio.locator(".destination-name").innerText(),/Partial BIN/);
  await studio.getByLabel("Target",{exact:true}).fill("4");
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  assert.ok(await button("Apply to table").isDisabled());
  await button("Open MAF Mode Table").click();
  await page.getByRole("button",{name:"Disabled",exact:true,pressed:true}).waitFor();
},["--open",dual],dir.path);
assert.deepEqual(await readFile(dual),full);
