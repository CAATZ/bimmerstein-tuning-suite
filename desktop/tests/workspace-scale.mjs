import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(6500);
  const id=name=>page.getByTestId(name);
  const cdp=await page.context().newCDPSession(page);
  const settle=()=>page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
  const capture=name=>page.screenshot({path:join(results,"arrange-"+scale+"-"+name+".png")});
  const change=async(width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await settle();
    assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
  };
  const geometry=async expected=>{
    await settle();
    const panes=await id("window-board").evaluate((board)=>{
      const b=board.getBoundingClientRect();
      return [...board.querySelectorAll(".frame")].map(el=>{
        const p=el.getBoundingClientRect();
        return {id:el.dataset.pane,x:p.left-b.left,y:p.top-b.top,w:p.width,h:p.height,
          inside:p.left>=b.left-1&&p.top>=b.top-1&&p.right<=b.right+1&&p.bottom<=b.bottom+1};
      });
    });
    assert.equal(panes.length,expected);
    assert.equal(new Set(panes.map(p=>p.id)).size,expected);
    for(const [i,p] of panes.entries()){
      assert.ok(p.inside&&p.w>0&&p.h>0,JSON.stringify(p));
      for(const other of panes.slice(i+1))assert.ok(p.x+p.w<=other.x+1||other.x+other.w<=p.x+1||
        p.y+p.h<=other.y+1||other.y+other.h<=p.y+1,JSON.stringify([p,other]));
    }
    return panes;
  };
  await change(2200,1100);
  const chosen=id("cell-0-0");
  await chosen.press("PageUp");
  await chosen.filter({hasText:"-15.75"}).waitFor();
  let n=1;
  await geometry(n);
  for(const [rom,table,chart] of [[0,0,true],[0,1],[1,0,true],[1,1],[2,2],[2,1,true],[2,3],[2,0,true]]){
    if(rom||table){
      await id("table-"+rom+"-"+table).click();
      await page.locator(".frame.active[data-testid=window-"+rom+"-"+table+"]").waitFor();
      await geometry(++n);
    }
    if(chart){
      await id("surface-toggle").click();
      await id("chart-window").waitFor();
      await geometry(++n);
    }
  }
  assert.equal(n,12);
  const initial=await geometry(12);
  await id("chart-window").getByTestId("plot").press("ArrowLeft");
  await settle();
  const camera=()=>id("chart-window").getByTestId("plot").getAttribute("data-camera");
  const moved=await camera();
  await capture("twelve");
  for(const [w,h] of [[3440,1440],[1920,1080],[1366,768],[1000,700],[540,360],[460,320]]){
    await change(w,h);
    await geometry(12);
    if(w===3440||w===460)await capture(String(w));
    if(w===460){
      const board=id("window-board");
      const tiles=board.locator("button.overview");
      assert.equal(await tiles.count(),12,"Use labeled tiles when grids cannot display even one useful row");
      const target=id("window-0-0");
      await target.getByRole("button",{name:"Maximize",exact:true}).click();
      await chosen.filter({hasText:"-15.75"}).waitFor();
      await target.getByRole("button",{name:"Restore",exact:true}).click();
      await settle();
      assert.equal(await tiles.count(),12);
    }
  }
  await change(2200,1100);
  assert.deepEqual(await geometry(12),initial);
  assert.equal(await id("chart-window-2-0").getByTestId("plot").getAttribute("data-camera"),moved);
  await id("window-0-0").getByRole("button",{name:"Maximize",exact:true}).click();
  await chosen.filter({hasText:"-15.75"}).waitFor();
  await chosen.press("Control+z");
  await chosen.filter({hasText:"-16.50"}).waitFor();
  await id("window-0-0").getByRole("button",{name:"Restore",exact:true}).click();
  assert.deepEqual(await geometry(12),initial);
  console.log("Mixed windows 1–12, three ROMs, six work areas, exact geometry, camera and retained Undo passed",scale);
});
