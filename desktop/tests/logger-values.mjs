import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale,selectDemo} from "./pilot.mjs";

await runPilot(async page=>{
  const next=page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(5500);
  const app=logger.getByTestId("logger"),plot=app.getByTestId("logger-plot");
  const button=name=>app.getByRole("button",{name,exact:true});
  const click=name=>button(name).click();
  const resize=await logger.context().newCDPSession(logger);
  const size=(width,height)=>resize.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
  await size(1280,800);
  // A newly opened WebView may still be on its initial blank document.
  await app.waitFor();
  await selectDemo(app);
  await logger.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{writeText:async text=>window.graphText=text}}));
  async function copySvg(){
    await logger.evaluate(()=>window.graphText="");
    await click("Export");
    assert.equal(await button("Save CSV").isDisabled(),!(await app.getByLabel("Graph sample",{exact:true}).isVisible()));
    await click("Copy SVG");
    const text=await logger.evaluate(()=>window.graphText);
    assert.match(text,/<svg\b/);
    return text;
  }
  const file=(name,text)=>({name,mimeType:"text/csv",buffer:Buffer.from(text)});
  await click("Review");
  await app.getByLabel("Comparison CSV").setInputFiles(file("first.csv","Time (s),Speed [RPM] (rpm)\n1,1000\n2,1100\n"));
  await plot.locator(".reference").first().waitFor();
  const ticks=await app.locator(".graph .tick").allTextContents();
  assert.ok(ticks.length>2);
  const copied=await copySvg();
  assert.deepEqual(await logger.evaluate(xml=>[...new DOMParser().parseFromString(xml,"image/svg+xml").querySelectorAll("text")]
    .map(t=>t.textContent).filter(t=>t!==""&&Number.isFinite(Number(t))),copied),ticks);
  await click("Remove comparison");
  await click("Step");
  await click("Instruments");
  const gauge=app.getByTestId("gauge-ECT");
  await gauge.getByTitle("Configure gauge").click();
  const high=gauge.getByLabel("High",{exact:true});
  await high.fill("80");
  await high.blur();
  await gauge.getByText(/High · Coolant/).waitFor();
  await click("Review");
  for(let i=0;i<16;i++)await click("Step");
  await click("Pause graph");
  async function checkWarning(reading){
    await app.locator(".graph .mono").filter({hasText:reading}).waitFor();
    const exported=await copySvg();
    assert.ok(exported.includes(reading));
    // Compare the line to the first and last curve readings. The additional
    // resume hint may resize the plot, so absolute Y positions can change.
    const positions=await plot.evaluate((svg,xml)=>{
      function relative(root){
        const line=root.querySelector('line[stroke-dasharray="4 3"]');
        const path=line.parentNode.querySelector("path").getAttribute("d");
        const xy=path.match(/-?\d+(?:\.\d+)?/g).map(Number);
        return (Number(line.getAttribute("y1"))-xy[1])/(xy.at(-1)-xy[1]);
      }
      return [relative(svg),relative(new DOMParser().parseFromString(xml,"image/svg+xml"))];
    },exported);
    // 80 °C relative to 82–87 °C gives the same fraction as 176 °F
    // relative to 179.6–188.6 °F.
    for(const position of positions)assert.ok(Math.abs(position+.4)<.02,String(position));
  }
  await checkWarning("87 °C");
  await app.getByLabel("Units for ECT").selectOption("°F");
  await app.getByText(/Resume graph to show/).waitFor();
  await checkWarning("87 °C");
  await click("Resume graph");
  await checkWarning("188.6 °F");
  await page.evaluate(()=>{
    const channel=new BroadcastChannel("editor-theme");
    channel.postMessage({appearance:"Light",uiSize:100});
    channel.close();
  });
  await plot.locator('.plot-heading[fill="#eceef1"]').first().waitFor();
  const color=await plot.locator(".plot-key").nth(1).evaluate(el=>getComputedStyle(el).stroke);
  await click("Diagnostics");
  assert.equal(await app.getByTestId("value-ECT").evaluate(el=>getComputedStyle(el.previousElementSibling).borderLeftColor),color);
  await click("Instruments");
  await gauge.getByText(/High · Coolant/).waitFor();
  assert.equal(await gauge.locator(".gauge-head span").evaluate(el=>getComputedStyle(el).color),color,
    "The alarm must keep the channel identifier in its graph color");
  await gauge.getByTitle("Configure gauge").click({button:"right"});
  await logger.getByRole("menuitem",{name:"Clear warning"}).click();
  await gauge.getByText(/High · Coolant/).waitFor({state:"hidden"});
  assert.equal(await gauge.locator(".gauge-head span").evaluate(el=>getComputedStyle(el).color),color);

  const name="measured-coolant-and-speed-very-long-capture-final-05.csv";
  const csv=file(name,"Index,Time (s),Speed [P9] (mph),Signal [P4] (V),Count [SEQ] (index),Ready [E218] (bool)\n0,0,0,0.00001,42,1\n1,5,60,0.00001,43,0\n");
  await app.getByTestId("open-csv").setInputFiles(csv);
  await app.getByText("0 / 2 samples",{exact:true}).waitFor();
  await app.getByRole("group",{name:"Parameters"}).getByLabel("Poll SEQ").waitFor();
  await app.getByRole("group",{name:"Switches"}).getByLabel("Poll E218").waitFor();
  await click("Step");
  await app.getByTestId("gauge-P4").getByText(/0\.00001 V/).waitFor();
  await app.getByTestId("gauge-E218").locator('[data-style="Switch"]').waitFor();
  await app.getByTestId("gauge-SEQ").locator('[data-style="Digital"]').waitFor();
  await click("Diagnostics");
  const signal=app.getByTestId("value-P4");
  await signal.getByText("0.00001").waitFor();
  assert.deepEqual(await signal.evaluate(el=>[...el.parentElement.cells].slice(-2).map(c=>c.textContent)),["0.00001","0.00001"]);
  await size(920,620);
  const source=button("Choose source");
  await source.waitFor();
  assert.ok((await source.getAttribute("title")).includes(name));
  assert.ok(await source.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
  await logger.screenshot({path:join(results,"logger-values-"+scale+".png")});
  await click("Review");
  await click("Full recording");
  await app.getByText("CSV · 2 loaded rows",{exact:true}).waitFor();
  await app.locator(".legend-label.mono").filter({hasText:"0.00001 V"}).waitFor();
  await app.getByLabel("Comparison CSV").setInputFiles(file("isolated.csv","Time (s),Signal [P4] (V)\n0,0.00002\n2,\n5,0.00003\n"));
  const markers=await plot.locator(".reference-points").getAttribute("d");
  assert.equal(markers.match(/M/g).length,2);
  assert.ok((await copySvg()).includes(markers));
  await click("Analyze selection…");
  const choose=app.getByRole("dialog",{name:"Analyze selection"});
  await choose.getByText(/0–5000 ms/).waitFor();
  await choose.getByRole("button",{name:"Dyno + ET"}).click();
  await click("Elapsed time");
  await click("Calculate");
  await app.getByRole("row").filter({hasText:"0–60 mph"}).getByText("5.00 s").waitFor();
  await app.getByTestId("dyno-csv").setInputFiles(file("metres.csv","Time,Speed [P9] (m/s)\n0,0\n1000,27\n"));
  await app.getByText("metres.csv",{exact:true}).waitFor();
  await click("Calculate");
  await app.getByText(/m\/s input → mph for timing/).waitFor();
  await click("Power & torque");
  const dyno=app.locator('input[accept=".dyno"]:not([aria-label])');
  await dyno.setInputFiles(file("narrow.dyno","Imperial\t2\t10\t3001\t20\t3000\n3000,9,20\n3001,10,19\n"));
  const speeds=app.locator(".rpm-tick");
  await speeds.first().waitFor();
  assert.deepEqual(await speeds.allTextContents(),["3000","3000.25","3000.5","3000.75","3001"]);
  await app.getByLabel("Reference Dyno run").setInputFiles(file("shared.dyno","Imperial\t2\t10\t3002\t19\t3001\n3001,9.96,19\n3002,10,18\n"));
  await click("Difference");
  await app.getByText("Δ 0.04 hp",{exact:true}).waitFor();
  assert.deepEqual(await speeds.allTextContents(),["3001"]);

  await click("Review");
  await app.getByTestId("open-csv").setInputFiles(file("precise.csv","Time,Sensor [P4] (V),Pressure [P5] (kPa)\n10000000,1.0001,1000\n10000001,1.0002,1001\n"));
  await app.getByText("0 / 2 samples",{exact:true}).waitFor();
  await click("Full recording");
  await app.locator(".legend-label.mono").filter({hasText:"1.0002 V"}).waitFor();
  await click("A / B");
  await app.locator(".cursors").getByText("10000001 ms",{exact:true}).waitFor();
  await app.locator(".cursors").getByText("10000000 ms",{exact:true}).waitFor();
  await click("Statistics");
  await app.getByRole("cell",{name:"1.00015",exact:true}).waitFor();
  await app.getByLabel("Comparison CSV").setInputFiles(file("ties.csv","Time,Sensor [P4] (V)\n99,1.0003\n99,1.0004\n"));
  await app.getByText(/aligned by sample/).waitFor();
  await plot.getByText("Sample",{exact:true}).waitFor();
  assert.ok((await copySvg()).includes(">Sample</text>"));
  await click("Instruments");
  await click("Step");
  await click("Step");
  await app.getByText("2 / 2 samples",{exact:true}).waitFor();
  const dial=app.getByTestId("gauge-P5").locator(".dial text");
  await dial.first().waitFor({state:"attached"});
  const labels=await dial.allTextContents();
  assert.equal(new Set(labels).size,labels.length);
  assert.deepEqual([labels[0],labels.at(-1)],["1000","1001"]);
  console.log("Paused warnings, exported markers, channel identity, precision, filenames and CSV timing passed.");
});
