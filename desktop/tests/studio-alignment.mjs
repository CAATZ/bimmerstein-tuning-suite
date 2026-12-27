import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using dir=await mkdtempDisposable(join(results,"studio-alignment-"));
const xml=join(dir.path,"map.xml"),bin=join(dir.path,"map.bin");
// Even the smallest orientation probe should overflow horizontally.
const bytes=Buffer.alloc(4096,101);
bytes.write("OK");
for(let i=0;i<112;i++)bytes[16+i]=i+1;
for(let i=0;i<20;i++)bytes[128+i]=i+1;
await writeFile(bin,bytes);
await writeFile(xml,`<rom><romid><xmlid>GRID</xmlid><internalidaddress>0</internalidaddress>
  <internalidstring>OK</internalidstring><filesize>4096</filesize></romid>
  <table name="Trim" category="Test" type="3D" storageaddress="100" sizex="112" sizey="20">
    <scaling expression="x-100" format="0.00"/>
    <table type="X Axis" name="Load" storageaddress="10"/>
    <table type="Y Axis" name="Speed" storageaddress="80"/>
  </table></rom>`);

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  const resize=(width,height)=>cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  const panes=studio.locator(".panes.split .scroll");
  const settle=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  async function geometry(){
    await settle();
    return panes.evaluateAll(items=>items.map(pane=>{
      const table=pane.querySelector("table"),box=table.getBoundingClientRect();
      // Measure data edges relative to the grid, excluding sticky labels.
      return {
        columns:[...table.rows[1].cells].slice(1).map(cell=>cell.getBoundingClientRect().left-box.left).concat(box.width),
        rows:[...table.rows].slice(1).map(row=>row.getBoundingClientRect().top-box.top).concat(box.height),
        x:pane.scrollLeft,y:pane.scrollTop,
        clipped:[...table.querySelectorAll("td,th")].some(cell=>cell.scrollWidth>cell.clientWidth)
      };
    }));
  }
  await resize(1920,1080);
  await page.getByRole("searchbox").fill("Trim");
  await page.getByTestId("table-0-0").click();
  await page.getByTestId("cell-0-0").click();
  await page.keyboard.press("Control+Shift+m");
  await button("Resample axes").click();
  await studio.getByLabel(/Target Y/).fill(Array.from({length:20},(_,i)=>10*(i+1)).join(" "));
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  const extrapolated=studio.getByTestId("analysis-224");
  assert.equal(await studio.locator("td.flagged").count(),2016);
  assert.match(await extrapolated.getAttribute("title"),/Extrapolated/);
  assert.equal(await studio.getByTitle("Next extrapolated cell").innerText(),"2016 extrapolated (90%)");
  await studio.getByTestId("analysis-112").click();
  await page.keyboard.press("ArrowDown");
  assert.ok(await extrapolated.evaluate(el=>el===document.activeElement));
  await studio.locator(".readout").getByText("Extrapolated").waitFor();
  await page.keyboard.press("F2");
  await studio.getByLabel("Local cell").waitFor();
  assert.equal(await extrapolated.evaluate(el=>getComputedStyle(el,"::after").content),"none");
  await page.keyboard.press("Escape");
  // Widen only the first Result column, leaving Source unchanged.
  const cell=studio.getByTestId("analysis-0");
  await cell.dblclick();
  await studio.getByLabel("Local cell").fill("-100");
  await studio.getByLabel("Local cell").press("Enter");
  await cell.filter({hasText:"-100.00"}).waitFor();
  const plot=studio.getByLabel("Plot",{exact:true});
  await plot.selectOption("Split");
  assert.equal(await panes.first().locator("td").first().innerText(),"1.00");
  assert.deepEqual(await panes.locator("tbody tr:last-child th").allInnerTexts(),["20","200"]);
  const fit=await geometry();
  await resize(900,650);
  await plot.selectOption("Grid");
  await button("Source").click();
  await button("Reset zoom").click();
  await button("Result").click();
  await button("Reset zoom").click();
  await settle();
  // The cursor stays visible, so opening Split need not emit a scroll event.
  const target=studio.getByTestId("analysis-"+(5*112+7));
  const active=studio.locator(".panes .scroll:not(.reference)");
  await active.evaluate(el=>el.scrollTo(165,0));
  await target.click();
  await settle();
  const left=await active.evaluate(el=>el.scrollLeft);
  assert.ok(left>0);
  await plot.selectOption("Split");
  const opened=await geometry();
  const dot=await target.evaluate(el=>{
    const marker=getComputedStyle(el,"::after");
    return [marker.backgroundColor===getComputedStyle(el).color,marker.borderRadius,marker.pointerEvents];
  });
  assert.deepEqual(dot,[true,"50%","none"]);
  await active.evaluate(el=>el.scrollTo(el.scrollLeft,40));
  await settle();
  const top=await active.evaluate(el=>el.scrollTop);
  assert.ok(top>0);
  await button("Source").click();
  const swapped=await geometry();
  await panes.last().evaluate(el=>el.scrollTo(el.scrollWidth,el.scrollHeight));
  const end=await geometry();
  await button("Cancel").click();
  await page.getByRole("button",{name:"Discard local work"}).click();
  for(const [a,b] of [fit,opened,swapped,end]){
    for(const axis of ["columns","rows"]){
      const drift=Math.max(...a[axis].map((edge,i)=>Math.abs(edge-b[axis][i])));
      assert.ok(drift<=1,`Split ${axis} drifted by ${drift}px`);
    }
    assert.ok(Math.abs(a.x-b.x)<=1 && Math.abs(a.y-b.y)<=1,`Split scroll mismatch (${a.x}, ${a.y}) vs (${b.x}, ${b.y})`);
    assert.ok(!a.clipped && !b.clipped,"All labels must fit their cells");
  }
  assert.ok(Math.abs(opened[0].x-left)<=1,"Preserve the visible selection on entering Split");
  assert.ok(Math.abs(swapped[0].x-left)<=1 && Math.abs(swapped[0].y-top)<=1,"Keep the same view when swapping layers");
  assert.ok(end[0].x>0 && end[0].y>0);
  console.log("Studio split geometry and scrolling passed.");
},["--def",xml,"--open",bin]);
