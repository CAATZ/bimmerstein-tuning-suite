import assert from "node:assert/strict";
import {readFile, readdir} from "node:fs/promises";
import {join} from "node:path";
import {runPilot, results, scale} from "./pilot.mjs";

await runPilot(async(page,dir)=>{
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(6000);
  const app=logger.getByTestId("logger"), graph=app.getByTestId("logger-plot");
  const click=name=>app.getByRole("button",{name,exact:true}).click();
  const slider=app.getByLabel("Graph sample");
  const paths=graph.locator("path:not(.points)");
  const ect=paths.nth(1);
  const pens=()=>paths.evaluateAll(list=>list.map(p=>p.getAttribute("stroke")));
  const readings=()=>app.locator(".graph .legend-label.mono").allTextContents();
  const samples=Array.from({length:604},(_,i)=>[10000+10*i,800+i,i%3===0 ? i/3 : ""].join(","));
  await app.getByTestId("open-csv").setInputFiles({
    name:"sparse.csv",mimeType:"text/csv",
    buffer:Buffer.from(["Time,Engine Speed (rpm) [RPM],Coolant Temp (°C) [ECT]",...samples].join("\n"))
  });
  await app.getByText("CSV playback",{exact:false}).first().waitFor();
  await click("Review");
  await app.getByLabel("Playback speed").selectOption("4");
  await click("Record playback");
  await click("Play");
  await app.getByText("End of file",{exact:true}).waitFor();
  // The earliest coolant reading of the last 200 predates the retained RPM rows.
  await slider.press("Home");
  assert.equal(await slider.getAttribute("aria-valuetext"),"10060 ms");
  assert.deepEqual(await readings(),["— rpm","2.000 °C"]);
  assert.equal((await paths.first().getAttribute("d")).match(/L/g)?.length,199,"dense RPM stays continuous");
  assert.doesNotMatch(await ect.getAttribute("d"),/L/,"two missing ECT rows between readings");
  assert.equal((await graph.locator("path.points").getAttribute("d")).match(/M/g)?.length,200);
  const colors=await pens();
  await logger.screenshot({path:join(results,"everyday-logger-sparse-"+scale+".png")});
  const files=join(dir,"recordings");
  const csv=(await readdir(files)).find(f=>f.endsWith(".csv"));
  const lines=(await readFile(join(files,csv),"utf8")).trim().split(/\r?\n/).slice(1);
  assert.equal(lines.length,604);
  lines.forEach((line,i)=>{
    const [,rpm,ect]=line.split(",");
    assert.equal(Number(rpm),800+i);
    if(i%3) assert.equal(ect,"");
    else assert.equal(Number(ect),i/3);
  });
  const open=graph=>app.getByRole("region",{name:"Channels"}).locator('input[accept=".xml"]').setInputFiles({
    name:"profile.xml", mimeType:"application/xml",
    buffer:Buffer.from(`<profile><parameters><parameter id="ECT" dash="selected" ${graph?'graph="selected"':''}/>
      <parameter id="RPM" graph="selected"/></parameters></profile>`)
  });
  await open(false);
  await ect.waitFor({state:"detached"});
  await open(true);
  await ect.waitFor({state:"attached"});
  assert.equal(await ect.getAttribute("d"),"");
  assert.deepEqual(await pens(),colors);
  await click("Follow latest");
  assert.deepEqual(await readings(),["1403.000 rpm","— °C"]);
  await click("Instruments");
  const gauge=app.getByTestId("gauge-ECT");
  await gauge.getByText("min 0.000 · max 201.000").waitFor();
  await gauge.getByTitle("Configure gauge").click();
  await gauge.getByLabel("Style",{exact:true}).selectOption("Trend");
  await gauge.getByRole("button",{name:"Done",exact:true}).click();
  const spark=gauge.locator(".spark");
  assert.equal(await gauge.locator(".instrument strong").innerText(),"201.000 °C");
  assert.equal(await spark.locator("circle").count(),1);
  // Rows 404–603 include 66 earlier isolated readings and the latest dot.
  const history=spark.locator('path[stroke="var(--meter)"]');
  assert.equal(await history.evaluate(p=>p.getTotalLength()),0,"No lines across missing rows");
  assert.equal((await history.getAttribute("d")).match(/h0/g)?.length,66,"Keep the isolated Trend readings");
  assert.equal(await history.evaluate(p=>getComputedStyle(p).strokeLinecap),"round");
  await gauge.screenshot({path:join(results,"sparse-trend-"+scale+".png")});
  const closed=page.waitForEvent("close",{timeout:6000});
  await page.keyboard.press("Control+q").catch(e=>{if(!page.isClosed())throw e;});
  await closed;
  console.log("Checked sparse rollover, cursor, profile re-add, colors, gauge range, Trend dots and all CSV rows.");
});
