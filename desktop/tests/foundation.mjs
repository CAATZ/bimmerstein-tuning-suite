import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const id=name=>page.getByTestId(name);
  const first=id("cell-0-0");
  const click=name=>page.getByRole("button",{name,exact:true}).click();
  const wait=()=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))));
  async function size(width,height) {
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await wait();
    const box=await first.boundingBox();
    assert.ok(box && box.x>=0 && box.x<width && box.y>0 && box.y<height,JSON.stringify({width,height,box}));
    return box;
  }
  const shot=name=>page.screenshot({path:join(results,"ux-"+scale+"-"+name+".png")});
  await size(540,390);
  await first.press("*");
  const factor=page.getByLabel("Math operand");
  await page.getByRole("alert").filter({hasText:"Enter a math operand"}).waitFor();
  assert.ok(await factor.evaluate(el=>document.activeElement===el));
  await factor.fill("2");
  await click("×");
  await first.filter({hasText:"-24.00"}).waitFor();
  await first.press("Control+z");
  await first.filter({hasText:"-16.50"}).waitFor();
  await size(1280,740);
  await first.click();
  const operand=page.getByLabel("Math operand");
  await operand.fill("0");
  await click("÷");
  await page.getByRole("alert").filter({hasText:"Cannot divide by zero"}).waitFor();
  assert.equal(await operand.inputValue(),"0");
  assert.equal((await first.textContent()).trim(),"-16.50");
  await operand.fill("2");
  await click("÷");
  await first.filter({hasText:"-8.25"}).waitFor();
  await first.press("Control+z");
  await first.filter({hasText:"-16.50"}).waitFor();
  await first.press("Control+a");
  await click("Edit menu");
  await page.locator(".menubar .panel").getByRole("button",{name:/Edit selection/}).click();
  const dialog=page.getByRole("dialog");
  await dialog.getByLabel("Operation").selectOption("rampx");
  await dialog.getByLabel("Start").fill("4");
  await dialog.getByLabel("End",{exact:true}).fill("9000");
  await dialog.getByLabel("End",{exact:true}).press("Enter");
  await dialog.getByText(/4 changed.*2 limited/).waitFor();
  await shot("math");
  assert.equal((await first.textContent()).trim(),"-16.50");
  await dialog.getByLabel("End",{exact:true}).press("Enter");
  await first.filter({hasText:"3.75"}).waitFor();
  await first.press("Control+z");
  await first.filter({hasText:"-16.50"}).waitFor();
  for(const [theme,ramp,text,font] of [["Dark","BimmerStein",100,11],["Light","Cividis",125,14],["High contrast","Inferno",100,11],["System","Viridis (perceptual)",110,14],["Dark","Classic Rainbow",85,7],["Light","BimmerStein",150,24]]){
    await click("Settings");
    await dialog.getByLabel("Theme").selectOption({label:theme});
    await dialog.getByLabel("Heatmap").selectOption({label:ramp});
    await dialog.getByLabel("Interface text").selectOption({label:text+"%"});
    await dialog.getByLabel("Base Value Font Size").fill(String(font));
    await click("OK");
    await dialog.waitFor({state:"hidden"});
    const initial=await size(1280,740);
    await shot(theme.replace(" ","-")+(font===7||font===24?"-"+font:""));
    await first.press("Control+=");
    await wait();
    assert.ok((await first.boundingBox()).height>initial.height);
    await first.press("Control+0");
    assert.equal(await page.getByLabel("Reset grid zoom").innerText(),"100%");
    // The original dimensions were measured in Fit, which can exceed 100%.
    await click("Fit");
    await size(1000,700);
    await size(540,360);
    await size(460,320);
    assert.ok(await first.evaluate(el=>{
      const b=el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2));
    }),"First cell must be reachable at "+text+"% and "+font+" pt");
    assert.ok(await first.evaluate(el=>{
      const grid=el.closest(".scroll").getBoundingClientRect();
      const content=document.createRange();
      content.selectNodeContents(el);
      return content.getBoundingClientRect().bottom<=grid.bottom;
    }),"Keep the entire first value legible at "+text+"% and "+font+" pt");
    if(theme==="Light")await shot(font===24?"tiny-24":"tiny");
    assert.deepEqual(await size(1280,740),initial);
  }
  console.log("Storage preview, grouped Undo, themes and deterministic zoom round trips passed",scale);
});
