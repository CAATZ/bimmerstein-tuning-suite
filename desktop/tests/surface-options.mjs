import {runPilot,scale} from "./pilot.mjs";
import assert from "node:assert/strict";
await runPilot(async p=>{
  const native=await p.evaluate(()=>typeof HTMLElement.prototype.showPopover==="function");
  const ua=await p.evaluate(()=>navigator.userAgent);
  console.log(ua,"native popovers",native);
  if(/Chrome\/109\./.test(ua))assert.ok(!native);
  const id=key=>p.getByTestId(key);
  const b=name=>p.getByRole("button",{name,exact:true});
  p.setDefaultTimeout(5000);
  const errors=[]; p.on("pageerror",e=>{console.log(e.message);errors.push(e.message)});
  const session=await p.context().newCDPSession(p);
  const setSize=async(width,height)=>{ await session.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});await p.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))))};
  await setSize(730,490);
  await id("surface-toggle").click();
  const surface=id("surface");
  await surface.locator("[data-rendered=true]").or(surface.getByRole("alert")).waitFor();
  console.log("WebGL render",await surface.locator("[data-rendered=true]").count());
  await b("View options").click();
  const opt=p.getByRole("group",{name:"Surface view options"});
  await opt.waitFor();
  assert.equal(await b("View options").getAttribute("aria-expanded"),"true");
  await b("Flip Y").click();
  await b("Close view options").click();
  await opt.waitFor({state:"hidden"});
  await p.waitForFunction(()=>document.querySelector('[aria-label="View options"]').getAttribute("aria-expanded")==="false");
  await b("View options").click();
  assert.equal(await b("Flip Y").getAttribute("aria-pressed"),"true");
  for(const [w,h] of [[650,420],[540,390],[1000,700]]){
    await setSize(w,h);
    const box=await opt.boundingBox();
    assert.ok(box && box.x>=0 && box.x+box.width<=w+1 && box.y>=0 && box.y+box.height<=h+1,
      "View options must stay visible at "+w+" × "+h+" "+JSON.stringify(box));
  }
  await p.keyboard.press("Escape");
  await opt.waitFor({state:"hidden"});
  await p.keyboard.press("Control+k");
  await p.getByRole("dialog",{name:/Go to Table/i}).waitFor();
  await p.keyboard.press("Escape");
  assert.deepEqual(errors,[]);
  console.log("View options, shortcut and resize passed");
})
