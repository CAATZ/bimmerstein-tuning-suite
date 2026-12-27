import assert from "node:assert/strict";
import {mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Studio operations "));
const xml=join(dir.path,"curve.xml"),bin=join(dir.path,"curve.bin");
const bytes=Buffer.alloc(0x6000);
bytes.write("OK");
bytes.set([10,20,30,30,30],0x100);
bytes.set([0,10,20,20,20],0x200);
await writeFile(bin,bytes);
await writeFile(xml,`<rom><romid><xmlid>CURVE</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
  <table type="2D" name="Padded curve" category="Tests" storageaddress="100" sizex="5">
    <scaling expression="x" format="0"/>
    <table type="X Axis" name="Speed" storageaddress="200"><scaling expression="x" format="0"/></table>
  </table></rom>`);

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const dialog=name=>page.getByRole("dialog",{name,exact:true});
  const studio=dialog("Map Studio");
  const button=(name,scope=studio)=>scope.getByRole("button",{name,exact:true});
  const values=async(scope=studio)=>(await scope.locator("td:visible").allInnerTexts()).map(Number);
  const center=studio.getByTestId("analysis-2");
  const waitCenter=value=>center.filter({hasText:String(value)}).waitFor();
  const key=name=>page.keyboard.press(name);
  await page.getByRole("searchbox").fill("Padded curve");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await key("Control+Shift+m");
  const input=studio.getByLabel("Local cell");
  const selected=studio.locator("td[aria-selected=true]");
  const confirm=dialog("Smooth entire curve");
  const repair=dialog("Review proposed repair");
  const smooth=dialog("Review proposed smoothing");
  async function edit(index,text){
    await studio.getByTestId("analysis-"+index).dblclick();
    await input.fill(text);
    await input.press("Enter");
    await input.waitFor({state:"hidden"});
  }

  // Repairing one padded point before generating any Result fixes all copies.
  await button("Find anomalies").waitFor();
  assert.ok(await button("Repair selection").isDisabled());
  await edit(4,"80");
  assert.deepEqual(await values(),[10,20,80,80,80]);
  await button("Repair selection").click();
  await repair.waitFor();
  assert.deepEqual(await values(repair),[10,20,30,30,30]);
  await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{writeText:async text=>window.copied=text}}));
  const menu=repair.getByRole("menu");
  const point=repair.locator("td").last();
  await point.click({button:"right"});
  await menu.waitFor();
  assert.deepEqual(await menu.locator("button span").allTextContents(),["Copy cell","Copy table"]);
  await menu.getByText("Copy cell").click();
  assert.equal(await page.evaluate(()=>window.copied),"30");
  await button("Difference",repair).click();
  await point.press("Shift+F10");
  await menu.waitFor();
  await page.screenshot({path:join(results,`proposal-copy-${scale}.png`)});
  await key("Escape");
  await menu.waitFor({state:"hidden"});
  assert.ok(await point.evaluate(el=>document.activeElement===el));
  await key("Shift+F10");
  await menu.getByText("Copy table").click();
  assert.equal(await page.evaluate(()=>window.copied),"[Table2D]\n0\t10\t20\t20\t20\n0\t0\t-50\t-50\t-50");
  await button("Update Source",repair).click();
  await studio.getByTestId("analysis-4").filter({hasText:"30"}).waitFor();
  assert.deepEqual(await values(),[10,20,30,30,30]);
  assert.equal(await selected.count(),1);
  await button("Reload Source").click();
  await studio.getByRole("button",{name:"Resample axes",exact:true}).click();

  // Source review must use the padded coordinates and preserve the edited Result on Cancel.
  await edit(1,"80");
  await button("Detect Padding").click();
  await button("Expand to Full Grid").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await edit(0,"17");
  await button("Source").click();
  await center.press("Control+a");
  await button("Repair selection").click();
  await studio.getByRole("alert").waitFor();
  assert.ok(await button("Result").isEnabled());
  await button("Find anomalies").click();
  await studio.getByRole("status").filter({hasText:"suspicious"}).waitFor();
  assert.deepEqual((await selected.allInnerTexts()).map(Number),[80]);
  await studio.getByText("1 suspect (20%)").waitFor();
  assert.match(await selected.getAttribute("title"),/Suspected anomaly/);
  const diamond=await selected.evaluate(el=>{
    const marker=getComputedStyle(el,"::after");
    return marker.content!=="none" && marker.clipPath.startsWith("polygon") && marker.borderRadius==="0px";
  });
  assert.ok(diamond,"An anomaly must have a visible diamond instead of the round extrapolation mark");
  await button("Smooth curve").click();
  await button("Cancel",confirm).click();
  for(const choice of ["Cancel","Update Source"]){
    await button("Repair selection").click();
    await repair.waitFor();
    assert.deepEqual(await values(repair),[10,20,30,30,30]);
    assert.deepEqual((await repair.locator("thead th[title]").allInnerTexts()).map(Number),[0,10,20,20,20]);
    await button("Difference",repair).click();
    assert.deepEqual(await values(repair),[0,-60,0,0,0]);
    await repair.getByText(/Updating Source clears Result/).waitFor();
    await button(choice,repair).click();
    await repair.waitFor({state:"hidden"});
    if(choice==="Cancel"){
      assert.deepEqual(await values(),[10,80,30,30,30]);
      await button("Result").click();
      assert.deepEqual(await values(),[17,45,80,55,30]);
      await button("Undo").click();
      await studio.getByTestId("analysis-0").filter({hasText:"10"}).waitFor();
      await button("Redo").click();
      await studio.getByTestId("analysis-0").filter({hasText:"17"}).waitFor();
      await button("Source").click();
    }
  }
  await studio.getByTestId("analysis-1").filter({hasText:"20"}).waitFor();
  assert.deepEqual(await values(),[10,20,30,30,30]);
  assert.ok(await button("Result").isDisabled() && await button("Apply to table").isDisabled());
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await edit(0,"17");
  await button("Source").click();
  await button("Smooth curve").click();
  await button("Review smoothing",confirm).click();
  await smooth.waitFor();
  assert.deepEqual(await values(smooth),[10,20,30,30,30]);
  await button("Update Source",smooth).click();
  await smooth.waitFor({state:"hidden"});
  // Even an unchanged Source proposal drops Result without adding a local Undo step.
  await button("Result").and(page.locator(":disabled")).waitFor();
  await button("Undo").click();
  assert.deepEqual(await values(),[10,80,30,30,30]);
  await button("Redo").click();
  assert.deepEqual(await values(),[10,20,30,30,30]);
  assert.deepEqual(await readFile(bin),bytes);
  await button("Reload Source").click();
  // Invalidating the preview leaves its expanded breakpoints as a local draft.
  await button("Discard local work",dialog("Discard local Map Studio work?")).click();
  await button("Expand to Full Grid").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await edit(2,"80");
  await waitCenter(80);

  // The frozen Python curve detector selects the spike and its two neighbors.
  const edited=[10,15,80,25,30];
  await button("Find anomalies").click();
  await selected.nth(2).waitFor();
  assert.deepEqual((await selected.allInnerTexts()).map(Number),[15,80,25]);
  await button("Next marked point").click();
  await center.and(page.locator(":focus")).waitFor();
  await studio.locator(".readout").getByText("Suspected anomaly").waitFor();
  assert.equal(await center.evaluate(el=>document.getElementById(el.getAttribute("aria-describedby"))?.textContent),"Suspected anomaly");
  assert.equal(await selected.count(),3,"Navigation preserves the complete repair selection");
  assert.deepEqual(await values(),edited);
  async function review(kind,proposed,difference){
    const panel=dialog("Review proposed "+kind);
    for(const choice of ["Cancel","Update Result"]){
      if(kind==="repair")await button("Repair selection").click();
      else {
        await button("Smooth curve").click();
        await button("Review smoothing",confirm).click();
      }
      await panel.waitFor();
      assert.deepEqual(await values(panel),proposed);
      await button("Difference",panel).click();
      assert.deepEqual(await values(panel),difference);
      await button(choice,panel).click();
      await panel.waitFor({state:"hidden"});
      if(choice==="Cancel"){
        assert.deepEqual(await values(),edited);
        assert.equal(await selected.count(),3);
        await button(kind==="repair"?"Repair selection":"Smooth curve").and(page.locator(":focus")).waitFor();
      }
    }
    await waitCenter(proposed[2]);
    assert.deepEqual(await values(),proposed);
  }
  await review("repair",[10,15,20,25,30],[0,0,-60,0,0]);
  // Smoothing a straight line should leave Repair as the most recent Undo step.
  await button("Smooth curve").click();
  assert.ok(await button("Cancel",confirm).evaluate(b=>b===document.activeElement));
  await button("Review smoothing",confirm).click();
  const unchanged=dialog("Review proposed smoothing");
  await unchanged.waitFor();
  assert.deepEqual(await values(unchanged),[10,15,20,25,30]);
  await button("Update Result",unchanged).click();
  await unchanged.waitFor({state:"hidden"});
  await button("Undo").click();
  await waitCenter(80);
  await button("Smooth curve").click();
  await button("Cancel",confirm).click();
  assert.ok(await button("Redo").isEnabled());
  await button("Smooth curve").click();
  const strength=confirm.getByLabel("Smoothing strength");
  await strength.fill("50");
  await button("Review smoothing",confirm).click();
  await smooth.waitFor();
  assert.deepEqual(await values(smooth),[10,25,60,35,30]);
  await smooth.locator("td").nth(2).press("Control+c");
  assert.equal(await page.evaluate(()=>window.copied),"60");
  await button("Cancel",smooth).click();
  await button("Smooth curve").click();
  await strength.fill("100");
  await button("Cancel",confirm).click();
  const smoothed=[10,35,40,45,30];
  await review("smoothing",smoothed,[0,20,-40,20,0]);
  assert.ok(await button("Redo").isDisabled());
  await key("Control+z");
  await waitCenter(80);
  await key("Control+y");
  await waitCenter(40);
  await button("Source").click();
  assert.deepEqual(await values(),[10,20,30,30,30]);
  assert.ok(await button("Undo").isDisabled());
  await button("Difference").click();
  for(const name of ["Find anomalies","Repair selection","Smooth curve"])assert.ok(await button(name).isHidden());
  await button("Result").click();
  await button("Apply to table").click();
  await studio.getByRole("grid",{name:"Source"}).waitFor();
  assert.deepEqual(await values(),smoothed);
  await button("Close").click();
  await studio.waitFor({state:"hidden"});
  const check=async(value,x)=>{
    await page.getByTestId("cell-0-2").filter({hasText:value}).waitFor();
    await page.getByTestId("x-2").filter({hasText:x}).waitFor();
  };
  await check("40","10");
  await key("Control+z");
  await check("30","20");
  await key("Control+y");
  await check("40","10");
  assert.deepEqual(await readFile(bin),bytes);
  await key("Control+s");
  await page.getByRole("status").filter({hasText:"Saved"}).waitFor();
  bytes.set(smoothed,0x100);
  bytes.set([0,5,10,15,20],0x200);
  assert.deepEqual(await readFile(bin),bytes);
  console.log("Edited Source and Result detection, repair and smoothing review, independent history and grouped Apply passed.");
},["--def",xml,"--open",bin]);
