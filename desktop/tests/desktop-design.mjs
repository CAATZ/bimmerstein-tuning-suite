import assert from "node:assert/strict";
import {runPilot,scale,results} from "./pilot.mjs";
import {join} from "node:path";

function luminance(rgb) {
  return rgb.slice(0,3).reduce((y,v,i)=>{
    const c=v/255;
    return y+[.2126,.7152,.0722][i]*(c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
  },0);
}

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const size=async (width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(async()=>{await document.fonts.ready; await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
  };
  const button=name=>page.getByRole("button",{name,exact:true});
  await size(1280,740);
  assert.deepEqual(await page.evaluate(()=>[document.documentElement,document.body,document.querySelector("#app")].map(el=>getComputedStyle(el).overflow)),["hidden","hidden","hidden"]);
  assert.equal(await button("Save").evaluate(el=>getComputedStyle(el).userSelect),"none");
  assert.equal(await page.getByLabel("Set value",{exact:true}).evaluate(el=>getComputedStyle(el).userSelect),"text");
  for(const theme of ["Dark","Light","High contrast"]){
    await button("Settings").click();
    const dialog=page.getByRole("dialog",{name:"Settings"});
    await dialog.getByLabel("Theme").selectOption({label:theme});
    await dialog.getByRole("button",{name:"OK",exact:true}).click();
    await dialog.waitFor({state:"hidden"});
    const colors=await page.getByTestId("rom-0").evaluate(el=>{
      // Exercise the warning style without changing the demo image.
      const copy=el.cloneNode(true);
      copy.removeAttribute("data-testid");
      copy.setAttribute("aria-pressed","true");
      copy.classList.add("warning");
      el.after(copy);
      const ctx=document.createElement("canvas").getContext("2d");
      const pixel=color=>{ctx.fillStyle=color;ctx.fillRect(0,0,1,1);return [...ctx.getImageData(0,0,1,1).data];};
      pixel(getComputedStyle(el.closest("nav")).backgroundColor);
      const bg=pixel(getComputedStyle(copy).backgroundColor),fg=pixel(getComputedStyle(copy).color);
      copy.remove();
      return [bg,fg];
    });
    const [a,b]=colors.map(luminance);
    assert.ok((Math.max(a,b)+.05)/(Math.min(a,b)+.05)>=4.5,theme+" checksum warning "+colors);
  }
  await page.screenshot({path:join(results,"design-"+scale+".png")});
});
