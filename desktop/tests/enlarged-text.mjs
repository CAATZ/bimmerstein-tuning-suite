import assert from "node:assert/strict";
import {runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1000,height:700,deviceScaleFactor:scale,mobile:false});
  const button=name=>page.getByRole("button",{name,exact:true});
  const settle=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  await button("Settings").click();
  const settings=page.getByRole("dialog",{name:"Settings"});
  await settings.getByLabel("Interface text").selectOption({label:"150%"});
  await settings.getByRole("button",{name:"OK",exact:true}).click();
  await settings.waitFor({state:"hidden"});

  const clipped=[];
  const axis=page.getByTestId("window-0-0").locator(".axis.vertical");
  for(const zoom of ["Reset grid zoom","Zoom grid out"]){
    await button(zoom).click();
    await settle();
    assert.equal(await axis.textContent(),"Load (%)");
    if(!await axis.evaluate(el=>el.scrollHeight<=el.clientHeight &&
      el.getBoundingClientRect().bottom<=el.parentElement.getBoundingClientRect().bottom+0.5)){
      clipped.push("Load (%) after "+zoom);
    }
  }

  await page.getByTestId("surface-toggle").click();
  const surface=page.getByTestId("surface");
  await surface.locator("[data-rendered=true]").waitFor();
  const slice=surface.getByLabel("Slice",{exact:true});
  async function traverse(controls){
    await surface.getByRole("button",{name:controls[0],exact:true}).click();
    await settle();
    const start=await slice.boundingBox();
    async function step(key,name){
      await page.keyboard.press(key);
      await settle();
      const focus=await surface.locator(":focus-visible").evaluate(el=>{
        const b=el.getBoundingClientRect();
        return {
          name:el.getAttribute("aria-label")||el.innerText,
          visible:[b.left+1,b.right-1].every(x=>el.contains(document.elementFromPoint(x,b.top+b.height/2)))
        };
      });
      assert.equal(focus.name,name);
      if(!focus.visible)clipped.push(key+" to "+name);
      assert.deepEqual(await slice.boundingBox(),start,"Slice should stay pinned");
    }
    for(const name of controls.slice(1))await step("Tab",name);
    for(const name of controls.slice(0,-1).reverse())await step("Shift+Tab",name);
  }
  const tools=["Camera view","Reference layer","Edit points"];
  const compact=await surface.getByLabel("Camera view").isHidden();
  await traverse(["Reset view",...(compact?[]:tools),"View options"]);
  await traverse(["View options",...(compact?tools:[]),"Projection","Surface style","Grid lines","Stepped","Flip X","Flip Y","Close view options"]);
  assert.deepEqual(clipped,[],"Keep units and focused surface tools fully visible");
});
