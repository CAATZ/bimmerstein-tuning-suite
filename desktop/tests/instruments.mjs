import {mkdtempDisposable,readFile} from "node:fs/promises";
import {join} from "node:path";
import assert from "node:assert/strict";
import {runPilot,results,scale,selectDemo} from "./pilot.mjs";

await using profile=await mkdtempDisposable(join(results,"instruments "));
for(const fresh of [true,false]){
  await runPilot(async page=>{
    const next=page.context().waitForEvent("page",{timeout:10000});
    await page.keyboard.press("Control+l");
    const logger=await next;
    logger.setDefaultTimeout(4000);
    const app=logger.getByTestId("logger");
    const click=name=>app.getByRole("button",{name,exact:true}).click();
    const gauge=id=>app.getByTestId("gauge-"+id);
    const rpm=gauge("RPM");
    const set=async n=>{for(let i=0;i<n;i++)await click("Step");};
    const cdp=await logger.context().newCDPSession(logger);
    const size=async(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    const shot=name=>logger.screenshot({path:join(results,"instruments-"+name+"-"+scale+".png")});
    await size(1440,900);
    await selectDemo(app);
    await set(4);
    await click("Instruments");
    if(fresh){
      await click("Cockpit");
      await rpm.locator(".tach").waitFor();
      await gauge("S1").locator(".signal").waitFor();
      const title=rpm.getByTitle("Configure gauge");
      const menu=rpm.getByLabel("Style",{exact:true});
      const checkBar=async name=>{
        const bar=await rpm.locator('[data-style="'+name+'"]').evaluate(el=>{
          const [low,high]=[...el.querySelectorAll(".bars span")].map(node=>node.getBoundingClientRect());
          const track=el.querySelector(".track").getBoundingClientRect();
          const value=el.querySelector("strong");
          const vertical=el.dataset.style==="Vertical";
          return {
            writingMode:getComputedStyle(value).writingMode,
            upright:getComputedStyle(el).transform==="none",
            length:vertical?track.height:track.width,
            thickness:vertical?track.width:track.height,
            ordered:vertical?high.bottom<=track.top && track.bottom<=low.top:low.right<=high.left,
          };
        });
        assert.ok(bar.writingMode==="horizontal-tb" && bar.upright && bar.ordered &&
          bar.length>bar.thickness && bar.thickness>0,name+" RPM bar "+JSON.stringify(bar));
      };
      for(const name of ["Tachometer","Needle","Horizontal","Vertical","Trend","Deviation","Dual","Switch","Digital"]){
        await title.click();
        await menu.selectOption(name);
        if(name==="Dual")await rpm.getByLabel("Second channel").selectOption("ECT");
        assert.ok(await rpm.locator('[data-style="'+name+'"]').isVisible(),"Live style preview");
        if(name==="Vertical"||name==="Horizontal")await checkBar(name);
        if(name==="Vertical")await shot("vertical");
        await rpm.getByRole("button",{name:"Done",exact:true}).click();
        await rpm.locator('[data-style="'+name+'"]').waitFor();
        if(name==="Vertical"){
          await click("Compact");
          await checkBar(name);
          await shot("vertical-compact");
          await click("Cockpit");
        }
        if(name==="Dual")await rpm.getByText(/Coolant Temp/).waitFor();
      }
      await title.click();
      await menu.selectOption("Tachometer");
      await rpm.getByLabel("Size",{exact:true}).selectOption("Featured");
      await rpm.getByLabel("High",{exact:true}).fill("5100");
      await rpm.getByLabel("High",{exact:true}).blur();
      await title.click();
      await rpm.locator(".limit").first().waitFor();
      await click("Favorite ECT");
      await click("Favorites");
      assert.equal(await app.getByLabel("Poll RPM",{exact:true}).count(),0);
      await click("Favorites");
      const graduation=await rpm.locator(".tach text").allTextContents();
      assert.ok(graduation.includes("1")&&graduation.includes("7"),"Read whole thousands of rpm on a 7,500 rpm scale");
      await shot("cockpit");
      const drag=app.getByRole("button",{name:"Move ECT",exact:true});
      const start=await drag.boundingBox(),end=await gauge("IAT").boundingBox();
      await logger.mouse.move(start.x+5,start.y+5);
      await logger.mouse.down();
      await logger.mouse.move(end.x+12,end.y+12,{steps:5});
      await logger.mouse.up();
      const order=await app.locator("[data-channel]").evaluateAll(els=>els.map(el=>el.dataset.channel));
      assert.ok(order.indexOf("IAT")<order.indexOf("ECT"));
      await click("Compact");
      await shot("compact");
      await click("Matrix");
      await size(540,360);
      const selection=app.getByRole("button",{name:"Channels",exact:true});
      await app.locator("#selection-dock").waitFor({state:"hidden"});
      assert.equal(await selection.getAttribute("aria-expanded"),"false");
      for(const [width,height] of [[540,360],[460,320],[1000,700],[1100,720],[1280,740]]){
        await size(width,height);
        await logger.waitForFunction(w=>innerWidth===w,width);
        assert.ok(await app.locator(".source").evaluate(el=>el.scrollWidth<=el.clientWidth+1),"Keep source and playback controls in view at "+width);
        assert.ok(await app.locator(".identity>span").evaluate(el=>el.scrollWidth<=el.clientWidth+1),"Keep the demo label readable at "+width);
        if(width>=1000){
          const dial=await rpm.locator(".dial").boundingBox(),digits=await rpm.locator(".instrument strong").boundingBox();
          assert.ok(dial.y+dial.height<=digits.y+1,"Dial leaves room for the numeric value");
        }
        if(width===540){
          await shot("tiny");
          await click("Choose source");
          await app.getByRole("button",{name:"Open recorded log…"}).waitFor();
          await logger.keyboard.press("Escape");
          await click("Channels");
          await app.getByLabel("Filter channels").waitFor();
          await click("Channels");
        }
      }
      await size(1440,900);
      await click("Cockpit");
    }else{
      await rpm.locator(".tach").waitFor();
      await rpm.locator(".limit").first().waitFor();
      await click("Favorites");
      await app.getByLabel("Poll ECT",{exact:true}).waitFor();
      assert.equal(await app.getByLabel("Poll RPM",{exact:true}).count(),0);
      await rpm.getByTitle("Configure gauge").click();
      assert.equal(await rpm.getByLabel("Size",{exact:true}).inputValue(),"Featured");
    }
    const close=page.waitForEvent("close",{timeout:6000});
    await page.keyboard.press("Control+q").catch(e=>{if(!page.isClosed())throw e;});
    await close;
  },["--demo"],profile.path);
  const settings=JSON.parse(await readFile(join(profile.path,"settings.json"),"utf8"));
  assert.equal(settings.dashboard.preset,"Cockpit");
  assert.deepEqual(settings.dashboard.favorites,["ECT"]);
  assert.ok(settings.dashboard.order.indexOf("IAT")<settings.dashboard.order.indexOf("ECT"));
}
console.log("All instruments, presets, drag reorder, favorite, limit, persisted size and session restore passed.");
