import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

// Long signed values occur in different columns of the two maps.
await mkdir(results,{recursive:true});
await using folder=await mkdtempDisposable(join(results,"paired-fit-"));
const file=name=>join(folder.path,name);
await writeFile(file("grid.xml"),`<rom><romid><xmlid>TEST</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring><filesize>1024</filesize></romid>
  <table name="Timing" category="Maps" type="3D" storageaddress="100" sizex="21" sizey="20">
    <scaling expression="x*0.375-23.6" format="0.00" units="deg"/>
    <table type="X Axis" name="Load" storageaddress="10"/>
    <table type="Y Axis" name="Speed" storageaddress="30"><scaling expression="x*100" format="0" units="rpm"/></table>
  </table></rom>`);
for(const name of ["A","B"]){
  const bytes=Buffer.alloc(1024);
  bytes.write("OK");
  for(let i=0;i<21;i++)bytes[16+i]=i*10;
  for(let i=0;i<20;i++)bytes[48+i]=(i+1)*4;
  for(let i=0;i<420;i++)bytes[256+i]=(name==="A"?i%21>=10:i%21<2)?0:95;
  await writeFile(file(name+".bin"),bytes);
}
await runPilot(async page=>{
  const cdp=await page.context().newCDPSession(page);
  const settle=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  const resize=async(width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.waitForFunction(w=>innerWidth===w,width);
    await settle();
  };
  const grids=page.locator(".frame .scroll table");
  const geometry=async()=>{
    await settle();
    return grids.evaluateAll(tables=>tables.map(table=>{
      const frame=table.closest(".frame"),scroll=table.parentElement;
      return {
        zoom:frame.querySelector('[aria-label="Reset grid zoom"]').textContent,
        font:getComputedStyle(table).fontSize,top:table.getBoundingClientRect().top,
        widths:[...table.rows[0].cells].map(cell=>cell.offsetWidth),
        heights:[...table.rows].map(row=>row.offsetHeight),
        overflow:[...table.querySelectorAll("td")].some(td=>td.scrollWidth>td.clientWidth),
        x:scroll.scrollLeft,y:scroll.scrollTop
      };
    }));
  };
  const aligned=async()=>{
    const [a,b]=await geometry();
    assert.deepEqual(a,b);
    assert.equal(a.overflow,false);
    return a;
  };
  await resize(3440,1392);
  await page.getByRole("searchbox",{name:"Filter tables"}).fill("Timing");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await page.getByRole("button",{name:"Pair windows",exact:true}).click();
  const shared=page.getByLabel("Shared scale");
  await shared.waitFor();
  const peer=page.locator(".frame:not(.active)");
  assert.deepEqual((await peer.locator("th.crosshair").allTextContents()).map(s=>s.trim()),["0.00","400"]);
  const wide=await aligned();
  await page.screenshot({path:join(results,"paired-fit-"+scale+".png"),scale:"css"});
  await shared.uncheck();
  const [a,b]=await geometry();
  assert.notEqual(a.zoom,b.zoom);
  await shared.check();
  assert.deepEqual(await aligned(),wide);
  await page.getByRole("button",{name:"Reverse pair"}).click();
  await page.locator(".frame.active[data-testid='window-1-0']").waitFor();
  assert.deepEqual(await aligned(),wide);
  await resize(1120,660);
  await peer.getByRole("button",{name:"Reset grid zoom"}).click();
  assert.equal((await aligned()).zoom,"100%");
  await peer.locator(".scroll").evaluate(el=>el.scrollTo(el.scrollWidth,el.scrollHeight));
  const end=await aligned();
  assert.ok(end.x>0 && end.y>0);
  const link=page.getByLabel("Link selection");
  await link.uncheck();
  await page.locator(".frame.active .scroll").evaluate(el=>el.scrollTo(0,0));
  const [left,right]=await geometry();
  assert.notEqual(left.y,right.y);
  await link.check();
  assert.equal((await aligned()).y,0);
  await shared.uncheck();
  for(let i=0;i<4;i++)await peer.getByRole("button",{name:"Zoom grid in"}).click();
  await page.getByTestId("cell-0-0").press("Control+End");
  await settle();
  const last=await peer.locator("tbody tr:last-child td:last-child").evaluate(cell=>{
    const viewport=cell.closest(".scroll"),rect=cell.getBoundingClientRect(),box=viewport.getBoundingClientRect();
    return {right:Math.round(rect.right-box.left-viewport.clientWidth),bottom:Math.round(rect.bottom-box.top-viewport.clientHeight)};
  });
  assert.ok(last.right<=1 && last.bottom<=1,"The linked cursor must stay visible at different zoom levels");
  await page.getByTestId("cell-19-20").press("Control+Home");
  await settle();
  // Start at the fourth data column and fifth row from the larger map.
  await peer.locator("table").evaluate(table=>{
    const widths=[...table.rows[0].cells].slice(1,4).map(c=>c.offsetWidth);
    table.parentElement.scrollTo(widths.reduce((a,b)=>a+b,0),4*table.rows[1].offsetHeight);
  });
  for(const map of await geometry()){
    assert.ok(Math.abs(map.x-map.widths.slice(1,4).reduce((a,b)=>a+b,0))<=1,"Follow the fourth column");
    assert.ok(Math.abs(map.y-4*map.heights[1])<=1,"Follow the fifth row");
  }
  await shared.check();
  await peer.getByRole("button",{name:"Fit",exact:true}).click();
  await resize(3440,1392);
  assert.deepEqual(await aligned(),wide);
  console.log("Shared Fit, manual zoom, linked scrolling and resize passed",a.zoom,b.zoom,"→",wide.zoom);
},["--def",file("grid.xml"),"--open",file("A.bin"),"--open",file("B.bin")],folder.path);
