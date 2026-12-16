import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const cdp=await page.context().newCDPSession(page);
  const size=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await size(1540,900);
  const id=name=>page.getByTestId(name);
  const surface=id("surface"), plot=surface.getByTestId("plot");
  await id("table-2-0").click();
  await id("cell-4-3").click();
  await id("surface-toggle").click();
  await surface.locator("[data-rendered=true]").waitFor();
  const options=surface.getByRole("button",{name:"View options",exact:true});
  await options.click();
  await surface.getByLabel("Projection").selectOption("Orthographic");
  await surface.getByLabel("Camera view").selectOption("Side");
  await options.click();
  const draw=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  await draw();
  await surface.screenshot({path:join(results,"surface-profile-"+scale+".png")});
  // Inspect the composed image, since WebGL may discard the drawing buffer after a frame.
  const png=await plot.screenshot();
  const coverage=await plot.evaluate(async (el,bytes)=>{
    const image=await createImageBitmap(new Blob([new Uint8Array(bytes)],{type:"image/png"}));
    const canvas=document.createElement("canvas");
    canvas.width=image.width;canvas.height=image.height;
    const ctx=canvas.getContext("2d");
    ctx.drawImage(image,0,0);
    image.close();
    const pixels=ctx.getImageData(0,0,canvas.width,canvas.height).data;
    ctx.fillStyle=getComputedStyle(el).getPropertyValue("--chart").trim();
    ctx.fillRect(0,0,1,1);
    const [r,g,b]=ctx.getImageData(0,0,1,1).data;
    const columns=new Set();
    for(let i=0;i<pixels.length;i+=4){
      if(Math.abs(pixels[i]-r)+Math.abs(pixels[i+1]-g)+Math.abs(pixels[i+2]-b)<40)columns.add(i/4%canvas.width);
    }
    return columns.size;
  },[...png]);
  assert.ok(coverage>20,"The side profile must be distinguishable from the background");
  await size(760,445);
  await draw();
  const slice=surface.getByLabel("Slice",{exact:true});
  await slice.selectOption("Column");
  await slice.selectOption("Surface");
  await options.focus();
  await draw();
  assert.ok(await slice.evaluate(el=>{
    const b=el.getBoundingClientRect();
    return [b.left+3,b.right-3].every(x=>el.contains(document.elementFromPoint(x,b.top+b.height/2)));
  }),"Both edges of the Slice selector should remain reachable at the end of the tool strip");
  await surface.screenshot({path:join(results,"surface-pinned-"+scale+".png")});
  const box=await plot.boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
  await page.mouse.wheel(0,-100);
  await page.waitForFunction(()=>JSON.parse(document.querySelector("[data-camera]").dataset.camera).zoom>1);
});
