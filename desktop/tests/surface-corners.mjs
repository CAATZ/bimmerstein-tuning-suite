import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1540,height:900,deviceScaleFactor:scale,mobile:false});
  const id=n=>page.getByTestId(n);
  const cell=(r,c)=>id("cell-"+r+"-"+c);
  const graph=id("surface"),plot=graph.getByTestId("plot");
  const draw=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  async function capture(name){
    await draw();
    await graph.screenshot({path:join(results,"corner-"+scale+"-"+name+".png")});
  }
  await id("table-2-0").click();
  await cell(4,3).click();
  await id("surface-toggle").click();
  await graph.locator("[data-rendered=true]").waitFor();
  await graph.getByTestId("surface-selection").getByText(/1\.313725.* V/).waitFor();
  assert.equal(await plot.locator(".coordinate:not([hidden])").count(),2);
  await capture("fresh");
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1600,height:900,deviceScaleFactor:scale,mobile:false});
  await draw();
  assert.ok(await graph.locator(".controls").evaluate(el=>el.scrollWidth<=el.clientWidth+1),
    "A tall, paired surface should expose its controls without scrolling");
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1540,height:900,deviceScaleFactor:scale,mobile:false});
  await draw();
  const end=cell(15,15);
  assert.equal((await end.innerText()).trim(),"1016.00");
  await end.dblclick();
  await end.locator("input").fill("512.50");
  await page.keyboard.press("Enter");
  await end.filter({hasText:"512.50"}).waitFor();
  await cell(4,3).click();
  await capture("lowered");
  await end.click();
  await graph.getByTestId("surface-selection").filter({hasText:"512.50"}).waitFor();
  await capture("selected");
  await graph.getByRole("button",{name:"View options",exact:true}).click();
  await graph.getByLabel("Projection").selectOption("Orthographic");
  await page.keyboard.press("Escape");
  await draw();
  // Read the actual canvas tick coordinates in CSS pixels, before rasterization.
  const labels=await plot.locator("canvas").first().evaluateHandle(canvas=>{
    const ctx=canvas.getContext("2d"),write=ctx.fillText.bind(ctx),ticks=[];
    ctx.fillText=(label,x,y,...args)=>{
      ticks.push({label,x,y});
      write(label,x,y,...args);
    };
    return (restore=false)=>{
      if(restore)ctx.fillText=write;
      return ticks.splice(0);
    };
  });
  for(const [name,a,b] of [["Front","15","250"],["Side","240","250"],["Top","15","240"]]){
    await graph.getByLabel("Camera view").selectOption(name);
    await draw();
    if(name!=="Top")await capture(name.toLowerCase());
    const ticks=await labels.evaluate((read,done)=>read(done),name==="Top");
    const numbers=ticks.map(t=>t.label);
    assert.equal(await plot.locator(".coordinate:not([hidden])").count(),name==="Top"?2:1);
    assert.ok(numbers.includes(a)&&numbers.includes(b),name+" axes "+numbers);
    assert.equal(numbers.filter(s=>s==="0").length,2,name+" must label only two visible axes. Drew "+numbers);
    if(name==="Top"){
      const bounds=await plot.boundingBox();
      const mark=await id("marker").boundingBox();
      const column=ticks.find(t=>t.label==="15");
      assert.ok(Math.abs(column.x+bounds.x-mark.x-mark.width/2)<1);
      await cell(0,15).click();
      await draw();
      const first=await id("marker").boundingBox();
      const row=ticks.find(t=>t.label==="0"&&t.x>column.x);
      assert.ok(row&&Math.abs(row.y+bounds.y-first.y-first.height/2)<1,"Row 0 aligns with its marker");
      await end.click();
    }
  }
  await labels.dispose();
  await capture("top");
  for(const stepped of [false,true]){
    if(stepped){
      await graph.getByRole("button",{name:"View options",exact:true}).click();
      await graph.getByRole("button",{name:"Stepped",exact:true}).click();
      await page.keyboard.press("Escape");
    }
    for(const r of [0,15])for(const c of [0,15]){
      const target=cell(r,c);
      await target.click();
      await draw();
      const mark=await id("marker").boundingBox();
      const box=await plot.boundingBox();
      const x=mark.x+mark.width/2,y=mark.y+mark.height/2;
      assert.ok(x>box.x&&x<box.x+box.width&&y>box.y&&y<box.y+box.height);
      await cell(7,7).click();
      await page.mouse.click(x+(c? -2:2),y+(r?-2:2));
      await target.and(page.locator('[aria-selected="true"]')).waitFor();
    }
  }
  await graph.getByLabel("Camera view").selectOption("Isometric");
  await graph.getByRole("button",{name:"View options",exact:true}).click();
  for(const name of ["Flip X","Flip Y"])await graph.getByRole("button",{name,exact:true}).click();
  await page.keyboard.press("Escape");
  await capture("reversed");
  await page.keyboard.press("Control+z");
  await end.filter({hasText:"1016.00"}).waitFor();
  await graph.getByRole("button",{name:"View options",exact:true}).click();
  for(const name of ["Flip X","Flip Y","Stepped"])await graph.getByRole("button",{name,exact:true}).click();
  await graph.getByLabel("Projection").selectOption("Perspective");
  await page.keyboard.press("Escape");
  await cell(4,3).click();
  await capture("restored");
  console.log("All four corners remained visible and selectable from above on both meshes. Undo restored the lowered corner.");
});
