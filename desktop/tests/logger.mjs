import assert from "node:assert/strict";
import { join } from "node:path";
import { results, scale, selectDemo } from "./pilot.mjs";

export async function checkLogger(page) {
  const app = page.getByTestId("logger");
  const click = name => app.getByRole("button", { name, exact: true }).click();
  const status = app.getByTestId("recording-status");
  const shot = name => page.screenshot({ path: join(results, `logger-${scale}-${name}.png`) });
  await app.waitFor();
  await selectDemo(app);
  await click("Step");
  await app.getByTestId("value-RPM").getByText("800", { exact: true }).waitFor();
  await page.evaluate(() => {
    window.loggerTest = new BroadcastChannel("logger-overlay");
    window.loggerTest.onmessage = event => { window.lastLoggerValue = event.data; };
  });
  await app.getByLabel("Filter channels").fill("ECT");
  await app.getByLabel("Units for ECT").selectOption("°F");
  await app.getByTestId("value-ECT").getByText("179.6", {exact:true}).waitFor();
  const coolant = app.getByRole("row").filter({has:page.getByTestId("value-ECT")});
  const range = coolant.getByRole("cell").nth(3);
  await range.filter({hasText:"179.6"}).waitFor();
  await click("Reset min/max");
  await range.filter({hasText:"—"}).waitFor();
  assert.equal(await app.getByTestId("value-ECT").textContent(),"179.6");
  await click("Instruments");
  const gauge = app.getByTestId("gauge-ECT");
  await gauge.getByText("min 179.6 · max 179.6").waitFor();
  await gauge.getByTitle("Configure gauge").click();
  await gauge.getByRole("button",{name:"Reset min/max"}).click();
  await gauge.getByText("min — · max —").waitFor();
  await gauge.getByTitle("Configure gauge").click();
  await click("Diagnostics");
  await click("Step");
  await range.filter({hasText:"179.6"}).waitFor();
  await app.getByLabel("Filter channels").fill("");
  await click("Record demo");
  await status.getByText("Recording", { exact: false }).waitFor();
  await status.getByText("Waiting for playback").waitFor();
  await status.getByText(/ecueditorlog_demo_/).waitFor();
  await shot("demo-recording");
  assert.ok(await app.getByLabel("Units for ECT").isDisabled());
  await click("Play");
  await click("Instruments");
  await app.getByTestId("gauge-RPM").waitFor();
  await shot("dashboard");
  const rpm = app.getByTestId("gauge-RPM");
  await rpm.getByTitle("Configure gauge").click();
  await rpm.getByLabel("Style").selectOption("Trend");
  await rpm.getByTitle("Configure gauge").click();
  await rpm.locator('svg path[d*="L"]').waitFor({ state: "attached" });
  await click("Review");
  await app.locator("svg[data-testid=logger-plot] path").first().waitFor({ state: "attached" });
  const traces = app.locator("svg[data-testid=logger-plot] path");
  const actionWidth = name=>app.getByRole('button',{name,exact:true}).evaluate(button=>button.offsetWidth);
  const pauseWidth=await actionWidth("Pause graph");
  await click("Pause graph");
  assert.equal(await actionWidth("Resume graph"),pauseWidth);
  const frozen = await traces.first().getAttribute('d');
  await app.getByLabel('Instruments RPM',{exact:true}).uncheck();
  await app.getByRole('button',{name:'Resume graph',exact:true}).waitFor();
  const recorded = await status.innerText();
  await page.waitForFunction(value=>document.querySelector('[data-testid=recording-status]').innerText!==value,recorded);
  assert.equal(await traces.first().getAttribute('d'),frozen);
  const graph=app.getByTestId("logger-plot");
  assert.match(await graph.getAttribute("aria-label"),/independent/i);
  await graph.getByText("time (s)",{exact:true}).waitFor();
  const pens=()=>traces.evaluateAll(paths=>paths.map(p=>p.getAttribute("stroke")));
  await app.getByLabel("Graph arrangement").selectOption("Split");
  const splitPens=await pens();
  assert.deepEqual(splitPens,["#3da8dc","#ffbd5b","#67d4a4","#c2a3ff","#4dd0e1","#ff8e98"]);
  await shot("split");
  await click("Resume graph");
  assert.notEqual(await traces.first().getAttribute('d'),frozen);
  await app.getByLabel("Graph arrangement").selectOption("Combined");
  assert.match(await graph.getAttribute("aria-label"),/shared/i);
  assert.deepEqual(await pens(),splitPens);
  await click("Pause graph");
  const legend=await app.locator(".graph .legend-label").allTextContents();
  assert.equal(legend.length,2*splitPens.length,"One title and value per selected channel");
  const labels=await app.locator(".graph .tick").allTextContents();
  assert.ok(labels.length>1 && labels.every(n=>Number.isFinite(Number(n))),"Both axes have numeric labels");
  await shot("graph");
  await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{value:{
    writeText:async text=>{window.graphSvg=text;}
  }}));
  await click("Export");
  await click("Copy SVG");
  const exported=await page.evaluate(()=>{
    const doc=new DOMParser().parseFromString(window.graphSvg,"image/svg+xml");
    return [...doc.querySelectorAll('text')].map(t=>t.textContent);
  });
  assert.deepEqual(exported,["time (s)",...labels,...legend],"SVG must match each paused tick, name and reading");
  await click("Export");
  await click("Save SVG");
  await app.getByText("Saved graph", { exact:false }).first().waitFor();
  await click("Resume graph");
  await click("Pause");
  await click("Stop Logging");
  await status.getByText("Stopped", {exact:false}).waitFor();
  await click("Save profile");
  await app.getByText("Saved profile", { exact:false }).first().waitFor();
  await click("End demo");
  await click("Diagnostics");
  await app.getByText("No source connected",{exact:true}).waitFor();
  await selectDemo(app);
  await app.getByTestId("value-RPM").getByText("Waiting", { exact: true }).waitFor();
  await app.getByTestId("open-csv").setInputFiles({
    name:"demo.csv",mimeType:"text/csv",
    buffer:Buffer.from("Time (msec),Speed (rpm) [A],Active () [S1]\n0.0,0,1\n100.0,,0\n")
  });
  await app.getByTestId("value-A").waitFor();
  await app.getByRole("button",{name:"Close log",exact:true}).waitFor();
  await click("Step");
  await app.getByTestId("value-A").getByText("0.000",{exact:true}).waitFor();
  await click("Choose source");
  await click("Stop replay");
  await app.getByTestId("value-A").getByText("Stale",{exact:true}).waitFor();
  await click("Restart replay");
  await click("Step");
  await click("Step");
  await app.getByTestId("value-A").getByText("Missing",{exact:true}).waitFor();
  await app.getByRole("button",{name:"Restart replay",exact:true}).waitFor();
  await shot("playback");
  await click("Close log");
  await app.getByText("No source connected",{exact:true}).waitFor();
  await app.getByTestId('open-csv').setInputFiles({
    name:'ties.csv',mimeType:'text/csv',buffer:Buffer.from('Time,Speed [X]\n0,4\n0,7\n')
  });
  await app.getByTestId('value-X').waitFor();
  await click("Step");
  await click("Step");
  await click("Review");
  const lastPoint=await traces.first().evaluate(p=>p.getPointAtLength(p.getTotalLength()).x);
  const cursor=graph.locator("line.cursor").last();
  assert.ok(Math.abs(Number(await cursor.getAttribute("x1"))-lastPoint)<0.01);
  await app.getByLabel("Graph sample").press("Home");
  const firstPoint=await traces.first().evaluate(p=>p.getPointAtLength(0).x);
  assert.ok(Math.abs(Number(await cursor.getAttribute("x1"))-firstPoint)<0.01);
  assert.ok(firstPoint<lastPoint);
  await click("Dyno");
  const rows = Array.from({length:31}, (_,i) => [100*i, 2100+100*i, 100, 55+i].join(","));
  await app.getByTestId("dyno-csv").setInputFiles({
    name:"pull.csv", mimeType:"text/csv",
    buffer:Buffer.from(["Time (msec),RPM,Throttle,Vehicle Speed", ...rows].join("\n"))
  });
  await click("Calculate");
  await app.getByTestId("dyno-result").getByText(/hp at 5100 rpm/).waitFor();
  await app.getByLabel("Dyno output units").selectOption("Metric");
  await app.getByTestId("dyno-result").getByText(/kW at 5100 rpm/).waitFor();
  await click("Runs");
  await click("Save run");
  await app.getByText("Run saved in temporary files.").waitFor();
  await shot("dyno");
  const before=await app.getByTestId("dyno-result").innerText();
  const info=app.getByText(/Offline estimate/);
  const metadata=await info.innerText();
  await app.getByLabel("Gear",{exact:true}).fill("0");
  await click("Calculate");
  await app.getByText(/Showing the previous result/).waitFor();
  assert.equal(await info.innerText(),metadata);
  assert.equal(await app.getByTestId("dyno-result").innerText(),before);
  await click("Elapsed time");
  await click("Calculate");
  await app.getByText("0.50 s").first().waitFor();
  await app.getByTestId("open-csv").setInputFiles({
    name:"air.csv",mimeType:"text/csv",
    buffer:Buffer.from("Time (msec),Wideband AFR (AFR) [P58],Target AFR (AFR) [P60]\n0,14.1,13.8\n100,13.2,13.1\n")
  });
  await click("AFR");
  await click("Step");
  await app.getByText("Mean AFR error 0.300").waitFor();
  await click("Step");
  await app.getByText("Mean AFR error 0.200").waitFor();
  await shot("afr");
  await click("Diagnostics");
  assert.equal(await page.evaluate(() => window.lastLoggerValue), undefined,
    "Synthetic and CSV replay should not wake the editor with empty overlays");
  await app.locator('input[type=file][multiple]').setInputFiles([
    {name:"demo.xml",mimeType:"application/xml",buffer:Buffer.from('<logger><protocol id="DS2"><ecuparam id="E1" name="Speed"><ecu id="DEMO001"><address>0xF000</address></ecu><conversions><conversion units="rpm" expr="x*10"/><conversion units="raw" expr="x"/></conversions></ecuparam></protocol></logger>')},
    {name:"demo.json",mimeType:"application/json",buffer:Buffer.from('{"12040016":"120ba044454d4f3030318b","12070601f000e2":"1205a050e7"}')}
  ]);
  await app.getByLabel("Units for E1").selectOption("raw");
  await app.getByRole("button",{name:"Record replay",exact:true,disabled:false}).waitFor();
  await click("Play");
  await app.getByTestId("value-E1").getByText("80",{exact:true}).waitFor();
  await page.waitForFunction(() => window.lastLoggerValue?.E1?.rpm === 800);
  assert.equal(await page.evaluate(()=>window.lastLoggerValue.E1.raw),80);
  await click("Pause");
  await page.waitForFunction(() => !Object.keys(window.lastLoggerValue).length);
  await page.evaluate(() => window.loggerTest.close());
  await checkCorrections(page);
}

export async function checkCorrections(page) {
  const app = page.getByTestId("logger");
  const button = name => app.getByRole("button", {name,exact:true});
  const header = "Time (msec),P18,P12,P8,P11,P2,P58,E2,P21,E19,E13,E218,E23";
  const readings = Array.from({length:9}, (_,i) =>
    [i*1000,1.3+i*0.08,30,1800,20,90,14,(i+1)/10,i+2,0.2+i/10,0.1,1,20].join(","));
  await app.getByTestId("open-csv").setInputFiles({
    name:"corrections.csv",mimeType:"text/csv",buffer:Buffer.from([header,...readings].join("\n"))
  });
  await app.getByTestId("value-P18").waitFor();
  await app.getByLabel("Playback speed").selectOption({label:"4×"});
  await button("Play").click();
  await app.getByText("End of file", {exact:true}).waitFor();
  await button("MAF").click();
  await button("Analyze").click();
  await app.getByText(/9 accepted/).waitFor();
  assert.ok(await button("Review in editor").isEnabled());
  await page.screenshot({ path: join(results, `logger-${scale}-maf.png`) });
  await button("Injector").click();
  await button("Analyze").click();
  await app.getByText(/1.000 ms/).first().waitFor();
  await page.screenshot({ path: join(results, `logger-${scale}-injector.png`) });
  await button("MAF").click();
  await button("Analyze").click();
  await button("Review in editor").click();
  await app.getByText(/Review opened in .*MAF/).waitFor();
}
