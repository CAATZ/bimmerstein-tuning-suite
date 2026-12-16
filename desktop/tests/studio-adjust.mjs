import assert from "node:assert/strict";
import {mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot} from "./pilot.mjs";

await using dir=await mkdtempDisposable(join(results,"Studio adjust "));
const xml=join(dir.path,"curve.xml"),bin=join(dir.path,"curve.bin");
const bytes=Buffer.alloc(0x6000);
bytes.write("OK");
bytes.set([10,20,30,30,30],0x100);
bytes.set([0,10,20,20,20],0x200);
await writeFile(bin,bytes);
await writeFile(xml,`<rom><romid><xmlid>CURVE</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring><filesize>24kb</filesize></romid>
  <table type="2D" name="Padded curve" category="Tests" storageaddress="100" sizex="5">
    <scaling expression="x" format="0" fineincrement="0.1" coarseincrement="3"/>
    <table type="X Axis" name="Speed" storageaddress="200"><scaling expression="x" format="0"/></table>
  </table></rom>`);

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const prompt=page.getByRole("dialog",{name:"Adjust selected cells",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  const cell=i=>studio.getByTestId("analysis-"+i);
  const waitValue=(i,value)=>cell(i).filter({hasText:new RegExp("^"+value+"$")}).waitFor();
  const values=async()=>(await studio.getByRole("gridcell").allInnerTexts()).map(Number);
  const key=name=>page.keyboard.press(name);
  async function checkDraftKeys(){
    const draft=studio.getByLabel("Local cell");
    for(const [stroke,text] of [["Minus","-"],["Equal","="],["Slash","/"],["Shift+KeyI","i"]]){
      await key(stroke);
      await draft.waitFor();
      assert.equal((await draft.inputValue()).toLowerCase(),text);
      await draft.press("NumpadAdd");
      assert.ok((await draft.inputValue()).endsWith("+"));
      await draft.press("Escape");
      await draft.waitFor({state:"hidden"});
    }
  }
  async function adjust(name,amount,choice="Adjust selection"){
    if(/^(Fine|Coarse) /.test(name))return button(name).click();
    if(name==="Set value…")await button(name).click();
    else{
      await button("Adjust").click();
      await menu.getByRole("menuitem",{name}).click();
    }
    if(amount===undefined)return;
    await prompt.getByRole("textbox").fill(String(amount));
    await prompt.getByRole("button",{name:choice,exact:true}).click();
    await prompt.waitFor({state:"hidden"});
  }
  await page.getByRole("searchbox").fill("Padded curve");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await key("Control+Shift+m");
  await studio.getByRole("button",{name:"Resample axes",exact:true}).click();
  const menu=studio.getByRole("menu",{name:"Adjust"});
  assert.ok(await button("Adjust").isDisabled(),"No empty adjustment menu before selecting a cell");

  const steps=studio.locator(".line.bar").getByRole("group",{name:"Quick adjustments"});
  const names=["Fine −","Fine +","Coarse −","Coarse +"];
  assert.deepEqual(await steps.getByRole("button").evaluateAll(el=>el.map(b=>b.ariaLabel)),names);
  for(const name of names){
    assert.ok(await button(name).isVisible());
    assert.ok(await button(name).isDisabled());
  }
  // A fine step smaller than one stored unit still advances a raw count.
  await cell(4).click();
  await button("Clear selection").click();
  assert.ok(await button("Fine +").isDisabled());
  await cell(4).press("PageUp");
  assert.equal(await cell(4).innerText(),"30");
  await cell(4).evaluate(el=>{
    const clipboardData=new DataTransfer();
    clipboardData.setData("text/plain","42");
    el.dispatchEvent(new ClipboardEvent("paste",{clipboardData,bubbles:true,cancelable:true}));
  });
  await studio.getByText("Pasted 1 cell",{exact:true}).waitFor();
  assert.equal(await cell(4).getAttribute("aria-selected"),"true","Paste at the focused cell after Clear selection");
  // The engine mirrors edits across all three copies of the padded endpoint.
  assert.deepEqual(await values(),[10,20,42,42,42]);
  await button("Undo").click();
  assert.deepEqual(await values(),[10,20,30,30,30]);
  await cell(4).click();
  await button("Hide options").click();
  assert.ok(await steps.isVisible());
  await cell(4).press("PageDown");
  await waitValue(4,29);
  await key("PageUp");
  await waitValue(4,30);
  await key("Shift+PageUp");
  await waitValue(4,33);
  await key("Shift+PageDown");
  await waitValue(4,30);
  await button("Show options").click();
  await cell(4).focus();
  await checkDraftKeys();
  await adjust("Fine +");
  await waitValue(4,31);
  await key("NumpadAdd");
  await waitValue(4,34);
  await key("Shift+Minus");
  await waitValue(4,31);
  await key("NumpadMultiply");
  await prompt.waitFor();
  assert.equal(await prompt.getByRole("textbox").inputValue(),"1");
  await key("Escape");
  await prompt.waitFor({state:"hidden"});
  assert.ok(await cell(4).evaluate(c=>c===document.activeElement));
  await adjust("Coarse +");
  await waitValue(4,34);
  await adjust("Add…",6);
  await waitValue(4,40);
  await adjust("Set value…",99,"Cancel");
  assert.deepEqual(await values(),[10,20,40,40,40]);
  await adjust("Divide…");
  const operand=prompt.getByRole("textbox");
  await operand.fill("0");
  await operand.press("Enter");
  await prompt.getByRole("alert").filter({hasText:"Division by zero"}).waitFor();
  assert.equal(await operand.inputValue(),"0");
  await operand.fill("1");
  await operand.press("Enter");
  await prompt.waitFor({state:"hidden"});
  assert.deepEqual(await values(),[10,20,40,40,40]);
  await button("Undo").click();
  await waitValue(4,34);
  await button("Detect Padding").click();
  await studio.getByText("Source · 3 points",{exact:true}).waitFor();
  const axis=[0,4,10,16,20];
  await studio.getByLabel(/Target X/).fill(axis.join(" "));
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  assert.deepEqual(await values(),[10,14,20,28,34]);
  await cell(4).click();
  await checkDraftKeys();
  await adjust("Coarse −");
  await waitValue(4,31);
  // Qt clears a preview for a real Source proposal even if storage rounds it away.
  await button("Source").click();
  await cell(0).click();
  await adjust("Add…",0);
  await button("Result").click();
  await waitValue(4,31);
  await button("Source").click();
  // This proposal would disappear if the UI rounded the operand to eight decimals.
  await adjust("Add…",0.000000001);
  const warning=page.getByRole("dialog",{name:"Discard edited result?"});
  await warning.getByRole("button",{name:"Keep editing"}).click();
  await button("Result").click();
  await waitValue(4,31);
  await button("Source").click();
  await adjust("Add…",0.000001);
  await warning.getByRole("button",{name:"Discard result"}).click();
  await studio.getByRole("status").filter({hasText:"Rounded to the same values"}).waitFor();
  assert.ok(await button("Result").isDisabled());
  assert.deepEqual(await values(),[10,20,34,34,34]);
  await button("Redo").click();
  await waitValue(4,40);
  await button("Undo").click();
  await waitValue(4,34);
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await cell(4).click();
  await adjust("Coarse −");
  await waitValue(4,31);
  await adjust("Fine −");
  await waitValue(4,30);
  await cell(0).click();
  for(const [name,amount,expected] of [
    ["Set value…",14,14],["Multiply…",2,28],["Divide…",4,7],
    ["Increase by Percent…",100,14],["Decrease by Percent…",50,7],["Subtract…",1,6]
  ]){
    await adjust(name,amount);
    await waitValue(0,expected);
  }
  // The shifted endpoints interpolate by the new uneven coordinates.
  await cell(4).click({modifiers:["Shift"]});
  await adjust("Interpolate Selection");
  await waitValue(2,18);
  const result=[6,11,18,25,30];
  assert.deepEqual(await values(),result);
  await button("Difference").click();
  assert.ok(await button("Adjust").isHidden());
  assert.ok(await steps.isHidden());
  await button("Result").click();
  await button("Undo").click();
  await waitValue(2,20);
  assert.deepEqual(await values(),[6,14,20,28,30]);
  await button("Redo").click();
  await waitValue(2,18);
  await button("Apply to table").click();
  await studio.getByRole("grid",{name:"Source"}).waitFor();
  assert.deepEqual(await values(),result);
  assert.equal(await studio.getByLabel(/Target X/).inputValue(),axis.join(" "));
  await button("Close").click();
  await studio.waitFor({state:"hidden"});
  const check=async(value,x)=>{
    await page.getByTestId("cell-0-2").filter({hasText:value}).waitFor();
    await page.getByTestId("x-2").filter({hasText:x}).waitFor();
  };
  await check("18","10");
  await key("Control+z");
  await check("30","20");
  await key("Control+y");
  await check("18","10");
  assert.deepEqual(await readFile(bin),bytes);
  await key("Control+s");
  await page.getByRole("status").filter({hasText:"Saved"}).waitFor();
  bytes.set(result,0x100);
  bytes.set(axis,0x200);
  assert.deepEqual(await readFile(bin),bytes);
  console.log("Map Studio Source and Result adjustments, interpolation, grouped Apply and Save passed.");
},["--def",xml,"--open",bin]);
