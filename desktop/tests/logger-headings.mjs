import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale,selectDemo} from "./pilot.mjs";

await runPilot(async page=>{
  const next=page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(4500);
  const app=logger.getByTestId("logger"),graph=app.getByTestId("logger-plot");
  await app.waitFor();
  const cdp=await logger.context().newCDPSession(logger);
  async function resize(width,height,font=87.5){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await logger.evaluate(size=>document.documentElement.style.fontSize=size+"%",font);
    await logger.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  }
  const button=name=>app.getByRole("button",{name,exact:true});
  const area=app.locator(".graph .viewport");
  const capture=name=>area.screenshot({path:join(results,"review-"+name+"-"+scale+".png")});
  await resize(1280,800);
  await selectDemo(app);
  await button("Review").click();
  for(let i=0;i<17;i++)await button("Step").click();
  await app.locator('[aria-label="Graph sample"][max="16"]').waitFor();
  await graph.scrollIntoViewIfNeeded();
  const mass=app.locator(".legend-label").filter({hasText:"Mass Airflow"});
  const box=await mass.boundingBox();
  await logger.mouse.click(box.x+20,box.y+box.height/2,{button:"right"});
  await logger.getByRole("menuitem",{name:"Plot options…"}).click();
  const options=logger.getByRole("dialog",{name:"Plot options"});
  assert.match(await options.locator("strong").first().innerText(),/Mass Airflow/,"Options target the channel under the heading");
  await logger.keyboard.press("Escape");

  async function check(count){
    const bands=await area.evaluate(root=>{
      const labels=[...root.querySelectorAll(".legend-label")];
      const names=labels.filter(el=>!el.classList.contains("mono"));
      const values=labels.filter(el=>el.classList.contains("mono"));
      const keys=[...root.querySelectorAll(".plot-key")];
      const plots=[...root.querySelectorAll("svg svg")];
      const axes=[...root.querySelectorAll(".value-axis")];
      const left=root.getBoundingClientRect().left;
      const ticksFit=[...root.querySelectorAll('.tick[data-anchor="end"]')].every(t=>t.getBoundingClientRect().left>=left-.5);
      return [...root.querySelectorAll(".plot-heading")].map((heading,i)=>{
        const h=heading.getBoundingClientRect(),plot=axes[i].getBoundingClientRect();
        const traces=plots[i].querySelectorAll("path:not(.points,.reference)");
        const inside=el=>{
          const r=el.getBoundingClientRect();
          return r.top>=h.top-.5 && r.bottom<=h.bottom+.5 && r.left>=h.left-.5 && r.right<=h.right+.5;
        };
        return {count:names.filter(inside).length,readings:values.filter(inside).length,
          keys:keys.filter(inside).length,
          linked:keys.filter(inside).every((line,j)=>line.getAttribute("stroke")===traces[j]?.getAttribute("stroke")),
          above:h.bottom<=plot.top+.5 && plot.top-h.bottom<=10*heading.getScreenCTM().d,
          separate:!i || axes[i-1].getBoundingClientRect().bottom<h.top,
          ticksFit,
          clear:labels.filter(inside).every((el,j,items)=>{
            const a=el.getBoundingClientRect();
            return !items.slice(j+1).some(other=>{
              const b=other.getBoundingClientRect();
              return a.left<b.right && b.left<a.right && a.top<b.bottom && b.top<a.bottom;
            });
          })};
      });
    });
    assert.equal(bands.length,count);
    assert.equal(bands.reduce((n,b)=>n+b.count,0),6);
    for(const b of bands)assert.ok(b.above && b.separate && b.linked && b.clear && b.ticksFit && b.count>0 && b.readings===b.count && b.keys===b.count,JSON.stringify(bands));
    return bands.map(b=>b.count);
  }
  assert.deepEqual(await check(5),[1,2,1,1,1]);
  await capture("grouped");
  await logger.screenshot({path:join(results,"review-window-"+scale+".png")});
  await resize(560,510,112.5);
  await check(5);
  await resize(560,1080,112.5);
  await capture("narrow");
  await resize(1280,800);
  const mode=app.getByLabel("Graph arrangement");
  for(const [name,count] of [["Split",6],["Combined",1],["Normalized",1],["Grouped",5]]){
    await mode.selectOption(name);
    await graph.locator("svg").nth(count-1).waitFor();
    await logger.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    await check(count);
    await capture(name.toLowerCase());
  }
  await button("Pause graph").click();
  const sample=app.getByLabel("Graph sample",{exact:true});
  await sample.press("Home");
  const limit=await sample.getAttribute("max");
  await button("Step").click();
  await app.getByLabel("Review IAT",{exact:true}).uncheck();
  await app.locator(".legend-label").filter({hasText:"Intake Air Temp"}).waitFor({state:"detached"});
  assert.equal(await sample.getAttribute("max"),limit,"Hiding a channel must not advance a paused graph");
  assert.equal(await sample.inputValue(),"0");
  await app.getByLabel("Review IAT",{exact:true}).check();
  await app.getByText("Resume graph to show the new channels or units.").waitFor();
  await button("Resume graph").click();
  assert.equal(Number(await sample.getAttribute("max")),Number(limit)+1);
  await button("Step").click();
  await app.locator('[aria-label="Graph sample"][max="18"]').waitFor();
  for(const [appearance,bar] of [["Light","#eceef1"],["High contrast","#101010"]]){
    await page.evaluate(appearance=>{
      const themes=new BroadcastChannel("editor-theme");
      themes.postMessage({appearance,uiSize:100});
      themes.close();
    },appearance);
    await graph.locator('.plot-heading[fill="'+bar+'"]').first().waitFor();
    await check(5);
    await capture(appearance.toLowerCase().replace(" ","-"));
  }
  await button("Export").click();
  await button("Save SVG").click();
  await app.locator("option").filter({hasText:/graph.*\.svg$/}).waitFor({state:"attached"});
  await page.keyboard.press("Control+q");
  console.log("Headers, channel keys, cursor readings and correct options target passed at both sizes.");
});
