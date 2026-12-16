import assert from "node:assert/strict";
import {mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Studio axes "));
const xml=join(dir.path,"axes.xml"),bin=join(dir.path,"axes.bin");
const bytes=Buffer.alloc(0x6000);
bytes.write("OK");
for(let i=0;i<20;i++){
  bytes.writeUInt16LE(250+i*300,0x500+2*i);
  bytes.writeUInt16LE(450+i*300,0x540+2*i);
}
bytes.set([1,2],0x580);
bytes.set([0,5,20],0x590);
await writeFile(bin,bytes);
const unit="mg/stroke [Limit = 5556]";
await writeFile(xml,`<rom><romid><xmlid>AXES</xmlid><internalidaddress>0</internalidaddress>
<internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
<table name="Axis widths" category="Test" type="3D" storageaddress="100" sizex="20" sizey="20">
  <scaling expression="x" format="0.000"/>
  <table type="X Axis" name="Load" storageaddress="500" storagetype="uint16" endian="little"><scaling expression="x/10" units="${unit}" format="0.0"/></table>
  <table type="Y Axis" name="Speed" storageaddress="540" storagetype="uint16" endian="little"><scaling expression="x" units="rpm" format="0"/></table>
</table>
<table name="Short labels" category="Test" type="3D" storageaddress="300" sizex="2" sizey="2">
  <scaling expression="x" format="0"/>
  <table type="X Axis" name="Load" storageaddress="500"><scaling expression="x" units="${unit}" format="0"/></table>
  <table type="Y Axis" name="Gear" storageaddress="580"><scaling expression="x" format="0"/></table>
</table>
${["X","Y"].map((axis,i)=>`<table name="Expand ${axis}" category="Test" type="3D" storageaddress="${i?"420":"400"}" sizex="3" sizey="3">
  <scaling expression="x" format="0"/>
  <table type="${axis} Axis" name="Editable" storageaddress="590"><scaling expression="x" format="0"/></table>
  <table type="Static ${i?"X":"Y"} Axis" name="Fixed"><data>1</data><data>3</data><data>7</data></table>
</table>`).join("")}</rom>`);

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  async function widths(scope=studio,labels=["450","6150"]){
    await page.evaluate(async()=>{
      await document.fonts.ready;
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
    });
    const grids=await scope.locator(".scroll table").evaluateAll(tables=>tables.map(table=>{
      const rows=[...table.querySelectorAll("tbody th")];
      const range=document.createRange();
      const widest=Math.max(...rows.map(th=>{
        range.selectNodeContents(th);
        return range.getBoundingClientRect().width;
      }));
      const style=getComputedStyle(rows[0]);
      const padding=parseFloat(style.paddingLeft)+parseFloat(style.paddingRight)+parseFloat(style.borderRightWidth);
      return {width:rows[0].offsetWidth,widest,padding,first:rows[0].innerText,last:rows.at(-1).innerText};
    }));
    assert.ok(grids.length);
    for(const {width,widest,padding,first,last} of grids){
      assert.deepEqual([first,last],labels);
      assert.ok(Math.abs(width-widest-padding)<=1,`Row header ${width}px for ${widest}px of digits`);
    }
    return grids;
  }
  await resize(1368,888);
  await page.getByRole("searchbox").fill("Axis widths");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await page.keyboard.press("Control+Shift+m");
  await studio.getByTestId("analysis-399").waitFor();
  const opening=await widths();
  const caption=await studio.locator(".axis-units").innerText();
  assert.ok(caption.includes(unit) && caption.includes("rpm"));
  await resize(1000,700);
  await widths();
  await resize(1368,888);
  assert.deepEqual(await widths(),opening);
  await button("Smooth table").click();
  await page.getByRole("button",{name:"Review smoothing"}).click();
  const review=page.getByRole("dialog",{name:"Review proposed smoothing"});
  await review.waitFor();
  assert.equal(await review.locator(".axis-units").innerText(),caption);
  await widths(review);
  await review.locator("td").nth(23).click();
  await page.keyboard.press("ArrowDown");
  assert.deepEqual(await review.locator("th.crosshair").allTextContents(),
    ["115","1050"],"The read-only proposal follows keyboard focus");
  await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{writeText:async text=>window.copied=text}}));
  await review.locator("td").last().press("Control+Shift+c");
  const copied=(await page.evaluate(()=>window.copied)).split("\n");
  assert.equal(copied[0],"[Table3D]");
  assert.equal(copied[1],"\t"+Array.from({length:20},(_,i)=>25+i*30).join("\t"));
  assert.deepEqual(copied.slice(2),Array.from({length:20},(_,i)=>(450+i*300)+"\t0.000".repeat(20)));
  await review.getByRole("button",{name:"Cancel"}).click();
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await studio.getByLabel("Plot",{exact:true}).selectOption("Split");
  assert.equal((await widths()).length,2);
  await button("Difference").click();
  await widths();
  await button("Cancel").click();
  await studio.waitFor({state:"hidden"});
  await page.keyboard.press("Control+F4");
  await page.getByRole("searchbox").fill("Short labels");
  await page.getByTestId("table-0-1").click();
  await page.getByTestId("cell-0-0").click();
  await page.keyboard.press("Control+Shift+m");
  await studio.getByTestId("analysis-3").waitFor();
  await widths(studio,["1","2"]);
  await button("Cancel").click();
  for(const [index,axis,fixed] of [[2,"X","Y"],[3,"Y","X"]]){
    await studio.waitFor({state:"hidden"});
    await page.getByRole("searchbox").fill("Expand "+axis);
    await page.getByTestId("table-0-"+index).click();
    await page.getByTestId("window-0-"+index).getByTestId("cell-0-0").click();
    await page.keyboard.press("Control+Shift+m");
    await button("Resample axes").click();
    await button("Expand "+axis+" to Full Grid").click();
    await studio.getByRole("grid",{name:"Result"}).waitFor();
    assert.equal(await studio.getByLabel(new RegExp("Target "+axis)).inputValue(),"0 10 20");
    assert.equal(await studio.getByLabel(new RegExp("Target "+fixed)).inputValue(),"1 3 7");
    await button("Cancel").click();
    await page.getByRole("button",{name:"Discard local work"}).click();
  }
  console.log("Studio row label sizing, resize, review, split and difference passed.",opening);
},["--def",xml,"--open",bin]);
