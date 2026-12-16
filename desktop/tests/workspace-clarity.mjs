import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4500);
  const cdp=await page.context().newCDPSession(page);
  const size=async(width,height,font="100%")=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(async font=>{
      document.documentElement.style.fontSize=font;
      await document.fonts.ready;
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
    },font);
  };
  const id=name=>page.getByTestId(name);
  const capture=name=>page.screenshot({path:join(results,name+"-"+scale+".png")});
  await size(1440,870);
  const failures=[];
  for(const theme of ["Dark","Light","High contrast"]){
    await page.getByRole("button",{name:"Settings",exact:true}).click();
    const settings=page.getByRole("dialog",{name:"Settings"});
    await settings.getByLabel("Theme").selectOption({label:theme});
    await settings.getByRole("button",{name:"OK",exact:true}).click();
    await settings.waitFor({state:"hidden"});
    await page.evaluate(()=>Promise.all([...document.querySelectorAll("input[placeholder]")]
      .flatMap(input=>input.getAnimations()).map(a=>a.finished)));
    const ratios=await page.locator("input[placeholder]:visible:enabled").evaluateAll(nodes=>{
      function light(color){
        return color.match(/\d+/g).slice(0,3).reduce((y,v,i)=>{
          const c=v/255;
          return y+[.2126,.7152,.0722][i]*(c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
        },0);
      }
      return nodes.map(input=>{
        let surface=input;
        while(getComputedStyle(surface).backgroundColor==="rgba(0, 0, 0, 0)")surface=surface.parentElement;
        const hint=getComputedStyle(input,"::placeholder");
        const bg=light(getComputedStyle(surface).backgroundColor),fg=light(hint.color);
        return [input.ariaLabel,(Math.max(bg,fg)+.05)/(Math.min(bg,fg)+.05),hint.opacity];
      });
    });
    assert.ok(ratios.some(([name])=>name==="Filter tables"));
    console.log(theme,ratios);
    for(const [name,ratio,opacity] of ratios)if(ratio<4.5||opacity!=="1")failures.push([theme,name,ratio]);
  }
  for(const n of ["0-1","2-1","2-2","2-0"]){
    await id("table-"+n).click();
    await id("window-"+n).waitFor();
  }
  for(const [w,h] of [[1000,700],[540,360],[460,320]]){
    await size(w,h,"112.5%");
    const geom=await page.locator(".tabs").evaluate(el=>{
      const a=el.querySelector(".active").getBoundingClientRect(),b=el.getBoundingClientRect();
      const button=el.querySelector(".active button:last-child");
      const close=button.getBoundingClientRect();
      // clientHeight is integral. Probe both actual hit edges at fractional DPI.
      const edges=[close.top+.5,close.bottom-.5].map(y=>
        document.elementFromPoint(close.left+close.width/2,y));
      const exposed=edges.every(node=>button.contains(node));
      return {w:el.clientWidth,dh:el.scrollHeight-el.clientHeight,top:close.top,hit:edges.map(n=>n?.ariaLabel||n?.className),
        height:close.height,exposed,
        revealed:a.x>=b.x-1&&a.right<=b.right+1};
    });
    if(!geom.revealed || geom.dh || !geom.exposed || geom.height<27.99)failures.push([w,geom]);
    await capture("tabs-"+w);
  }
  assert.deepEqual(failures,[]);
});
