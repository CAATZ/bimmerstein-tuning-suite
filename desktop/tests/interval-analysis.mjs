import {join} from "node:path";
import {readFile,readdir} from "node:fs/promises";
import assert from "node:assert/strict";
import {runPilot,scale,results} from "./pilot.mjs";

await runPilot(async(page,dir)=>{
  page.setDefaultTimeout(6500);
  await page.getByTestId("table-2-0").click();
  await page.getByTestId("cell-15-15").waitFor();
  const name=await page.getByTestId("rom-2").getAttribute("title");
  const path=join(dir,name), before=await readFile(path);
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(7000);
  const app=logger.getByTestId("logger");
  const button=name=>app.getByRole("button",{name,exact:true});
  const click=name=>button(name).click();
  const shot=(name,window=logger)=>window.screenshot({path:join(results,"interval-"+scale+"-"+name+".png")});
  const rows=Array.from({length:230},(_,i)=>{
    const n=i-1;
    return [42000+Math.min(i,12)*1000+Math.max(0,i-12),1.3+n*.08,108,2100+150*n,68,194,14,
        (n+1)/10,n+2,3,1,+(n!==4),20,n===7?"":13.8,n*10,100].join(",");
  });
  const header="Time (msec),Voltage [P18] (V),Air [P12] (kg/h),RPM [P8] (rpm),IAT [P11] (°F),Coolant [P2] (°F),AFR [P58] (AFR),E2,P21,E19,E13,E218,E23,Target [P60] (AFR),Speed [P9] (km/h),Throttle [P13] (%)";
  await app.getByTestId("open-csv").setInputFiles({name:"pull.csv",mimeType:"text/csv",buffer:Buffer.from([header,...rows].join("\n"))});
  await app.getByText("0 / 230 samples",{exact:true}).waitFor();
  await app.getByLabel("Playback speed").selectOption({label:"4×"});
  await click("Recording options");
  await app.getByPlaceholder("Log name").fill("analysis");
  await app.getByLabel("Absolute time").check();
  await click("Recording options");
  await click("Record playback");
  await click("Play");
  await app.getByText("End of file",{exact:true}).waitFor();
  const folder=join(dir,"recordings");
  const file=join(folder,(await readdir(folder)).find(s=>s.endsWith(".csv")));
  const saved=(await readFile(file,"utf8")).trim().split(/\r?\n/);
  assert.equal(saved.length,231);
  assert.deepEqual(saved.slice(1).map(row=>Number(row.split(",")[0])),rows.map(row=>Number(row.split(",")[0])));
  await app.getByTestId("open-csv").setInputFiles(file);
  await app.getByText("0 / 230 samples",{exact:true}).waitFor();
  const choose=app.getByRole("dialog",{name:"Analyze selection"});
  async function analyzeRange(target) {
    await click("Review");
    await click("Full recording");
    await app.getByText("230 rows",{exact:true}).waitFor();
    await app.getByLabel("From row").fill("2");
    await app.getByLabel("To row").fill("13");
    await click("Show range");
    await app.getByText("12 rows",{exact:true}).waitFor();
    await click("Analyze selection…");
    await choose.getByText(/rows 2–13 · 43000–54000 ms/).waitFor();
    await choose.getByRole("button",{name:target,exact:true}).click();
  }
  await analyzeRange("Dyno + ET");
  // Compact windows already collapse this panel when switching to Dyno.
  if(await button("Channels").getAttribute("aria-expanded")==="true")await click("Channels");
  await app.getByRole("region",{name:"Channels",exact:true}).waitFor({state:"hidden"});
  await click("Diagnostics");
  if(await button("Channels").getAttribute("aria-expanded")==="false")await click("Channels");
  const visible=app.getByRole("checkbox",{name:/^Instruments /}).first();
  await visible.click();
  await click("Reset min/max");
  await click("Dyno");
  await app.getByText(/rows 2–13/).first().waitFor();
  if(await button("Channels").getAttribute("aria-expanded")==="true")await click("Channels");
  await click("Calculate");
  await app.getByTestId("dyno-result").waitFor();
  await app.getByText(/Offline estimate.*rows 2–13.*order 9/).waitFor();
  await click("Runs");
  await click("Save run");
  await app.getByText("Run saved in temporary files.").waitFor();
  const ref=join(folder,(await readdir(folder)).find(s=>s.endsWith(".dyno")));
  await click("Reference");
  await click("Set as reference");
  await app.getByLabel("Gear",{exact:true}).fill("1.8");
  await app.getByText(/Inputs changed/).waitFor();
  await click("Calculate");
  await app.getByText(/Offline estimate.*gear 1.8/).waitFor();
  await app.getByLabel("Dyno output units").selectOption("Metric");
  await app.getByTestId("dyno-result").getByText(/kW/).waitFor();
  await click("Reference");
  await click("Clear reference");
  assert.ok(await app.locator("#dyno-reference").isHidden(),"Clearing a reference closes its menu");
  await app.getByLabel("Reference Dyno run").setInputFiles(ref);
  await app.getByText(/Dashed reference/).waitFor();
  const cursor=app.getByLabel("Dyno cursor");
  await cursor.fill("700");
  assert.ok(await cursor.evaluate(el=>el.getBoundingClientRect().bottom<=el.closest("section").getBoundingClientRect().bottom+1),
    "The cursor stays inside the plot panel when the reference controls appear");
  await shot("overlay");
  await click("Difference");
  await app.getByText(/Current − reference/).waitFor();
  await shot("delta");
  // Only the upper portion overlaps. The same sample has a different index.
  await click("Overlay");
  await app.getByLabel("Reference Dyno run").setInputFiles({
    name:"partial.dyno",mimeType:"text/plain",
    buffer:Buffer.from("Metric\t2\t30\t3750\t80\t3000\n3000,26,80\n3750,30,75\n")
  });
  await app.getByText(/Dashed reference.*partial\.dyno/).waitFor();
  await cursor.fill("700");
  const rpm=await cursor.getAttribute("aria-valuetext");
  assert.ok(Math.abs(parseFloat(rpm)-3150)<.01);
  await click("Difference");
  assert.equal(await cursor.getAttribute("aria-valuetext"),rpm);
  const markers=app.getByRole("img",{name:"Power and torque differences at shared RPM"}).locator("g .active");
  assert.deepEqual(await markers.evaluateAll(nodes=>nodes.map(n=>n.localName)),["circle","rect"]);
  await click("Overlay");
  assert.equal(await cursor.getAttribute("aria-valuetext"),rpm);
  // Partial overlap removes the first row. Two different samples share 3000 rpm.
  await app.getByRole("group",{name:"Run files"}).locator('input[type="file"]').setInputFiles({
    name:"repeated.dyno",mimeType:"text/plain",
    buffer:Buffer.from("Metric\t2\t32\t3000\t93\t3000\n2500,24,70\n3000,27,81\n3000,32,93\n3500,31,84\n")
  });
  await app.getByText(/repeated\.dyno · loaded run/).waitFor();
  const readings=()=>app.locator(".cursor strong").allTextContents();
  await cursor.fill("2");
  assert.deepEqual(await readings(),["32.0 kW","93.0 N·m"]);
  await click("Difference");
  assert.deepEqual(await readings(),["Δ 6.0 kW","Δ 13.0 N·m"]);
  await cursor.press("ArrowLeft");
  assert.deepEqual(await readings(),["Δ 1.0 kW","Δ 1.0 N·m"]);
  await cursor.press("ArrowRight");
  await click("Overlay");
  assert.deepEqual(await readings(),["32.0 kW","93.0 N·m"]);
  await click("Elapsed time");
  await click("Calculate");
  await app.getByText(/start 43.000 s/).waitFor();
  await app.getByRole("row").filter({hasText:"0–60 mph"}).getByText("10.00 s").waitFor();
  await app.getByText(/Incomplete launch/).waitFor();
  await shot("et");
  await click("AFR");
  await app.getByText(/11 pairs · 1 missing/).waitFor();
  await app.getByText("Mean AFR error 0.200").waitFor();
  await shot("afr");
  await click("Injector");
  await click("Analyze");
  await app.getByText(/1.000 ms/).first().waitFor();
  await click("MAF");
  await app.getByLabel("Polynomial order").fill("4");
  const inputs=app.getByRole("region",{name:"MAF analysis"});
  await inputs.locator("summary").filter({hasText:"Channels"}).click();
  const correction=inputs.getByRole("combobox",{name:"Correction",exact:true});
  await correction.selectOption("E19");
  await inputs.getByText(/different channels/).waitFor();
  assert.ok(await button("Analyze").isDisabled());
  await correction.selectOption("E13");
  const expanded=inputs.locator("details[open] > summary").filter({hasText:"Channels"});
  if(await expanded.isVisible())await expanded.click();
  await click("Analyze");
  const maf=app.getByRole("region",{name:"MAF analysis"});
  await maf.getByText(/11 accepted · 1 rejected/).waitFor();
  await maf.getByText(/Open loop · 1/).waitFor();
  // A constant 4% fit should have one 4% tick at the measured height.
  const chart=maf.getByRole("img",{name:"Total fuel trim by MAF voltage"});
  const ticks=await chart.locator("text").evaluateAll(nodes=>nodes
    .filter(el=>Number(el.textContent)===4).map(el=>el.getBoundingClientRect().toJSON()));
  assert.equal(ticks.length,1);
  const sample=await chart.locator("circle").first().boundingBox();
  assert.ok(Math.abs(ticks[0].y+ticks[0].height/2-sample.y-sample.height/2)<ticks[0].height/2);
  await shot("maf");
  await click("Dyno");
  await click("Power & torque");
  assert.equal(await app.getByLabel("Gear",{exact:true}).inputValue(),"1.8");
  await click("MAF");
  assert.equal(await app.getByLabel("Polynomial order").inputValue(),"4");
  await click("Step");
  await app.getByText("1 / 230 samples",{exact:true}).waitFor();
  await click("Review in editor");
  await app.getByText(/Review opened in/).waitFor();
  const dialog=page.getByRole("dialog",{name:"Review correction"});
  await dialog.getByText(/Recording rows 2–13/).waitFor();
  await dialog.getByText(/extrapolate beyond measured/).waitFor();
  assert.equal(await dialog.locator("tr.extrapolated").count(),26);
  await dialog.getByText(/MAF · Folded/).waitFor();
  const heading=dialog.getByRole("heading");
  assert.ok(await heading.evaluate(el=>el.clientHeight>=Math.floor(parseFloat(getComputedStyle(el).lineHeight))),
    "The correction target needs a full line above the scrolling rows");
  await shot("apply",page);
  await click("Step");
  await app.getByText("2 / 230 samples",{exact:true}).waitFor();
  await dialog.getByRole("button",{name:"Apply correction"}).click();
  const status=msg=>page.getByRole("status").filter({hasText:msg}).waitFor();
  await status("Correction applied");
  assert.ok(await page.locator("td.changed").count()>0);
  await page.keyboard.press("Control+z");
  await status("Undone");
  assert.equal(await page.locator("td.changed").count(),0);
  assert.deepEqual(await readFile(path),before);
  await page.keyboard.press("Control+y");
  await page.locator("td.changed").first().waitFor();
  await page.keyboard.press("Control+s");
  await status("Saved");
  const expected=Buffer.from(before);
  for(let i=0;i<256;i++){
    if(i/51<1.2||i/51>2.6)continue;
    expected.writeUInt16LE(Math.round(Math.floor(i*i/4)*1.04),0x400+i*2);
  }
  assert.deepEqual(await readFile(path),expected);
  await page.keyboard.press("F5");
  await status("Reopened");
  assert.deepEqual(await readFile(path),expected);
  assert.equal(await page.locator("td.changed").count(),0);
  await app.getByRole("button",{name:"Use latest samples"}).click();
  await app.getByText(/2 recent samples/).first().waitFor();
  assert.ok(!await button("Review in editor").isVisible());
  // Stopping replay leaves the file available but the recent readings stale.
  await click("Choose source");
  await app.getByRole("group",{name:"Logger sources"}).getByRole("button",{name:"Stop replay"}).click();
  await button("Restart replay").waitFor();
  assert.ok(await button("Analyze").isDisabled());
  await analyzeRange("AFR");
  await app.getByText("Mean AFR error 0.200").waitFor();
  await click("Injector");
  await click("Analyze");
  await app.getByText(/1.000 ms/).first().waitFor();
  await click("MAF");
  await click("Analyze");
  await maf.getByText(/11 accepted · 1 rejected/).waitFor();
  await click("Review in editor");
  await dialog.getByText(/Recording rows 2–13/).waitFor();
  await dialog.getByRole("button",{name:"Cancel"}).click();
  await dialog.waitFor({state:"hidden"});
  // A fixed CSV interval is immutable while its cursor moves. Missing intake
  // temperature must be opted out, and a bad speed reading stays a gap.
  const sparse=["Time (s),P18,P12,P8,P2,P58,E19,E13,E218,E23,P9",
    ...Array.from({length:10},(_,i)=>[i*60,1.3+i*.11,30,2000,90,14,5000,0,1,25,i?"":"N/A"].join(","))];
  await app.getByTestId("open-csv").setInputFiles({name:"sparse.csv",mimeType:"text/csv",buffer:Buffer.from(sparse.join("\n"))});
  await app.getByText(/1 invalid CSV reading left blank.*P9/).waitFor();
  await click("Review");
  await click("Full recording");
  await app.getByText("10 rows",{exact:true}).waitFor();
  await click("Analyze selection…");
  await choose.getByRole("button",{name:"MAF",exact:true}).click();
  assert.ok(await button("Analyze").isDisabled());
  const filters=maf.locator("summary").filter({hasText:"Sample filters"});
  await filters.click();
  await maf.getByRole("checkbox",{name:"Intake temperature",exact:true}).uncheck();
  await filters.click();
  await maf.getByText(/Filters off · Intake temperature/).waitFor();
  await click("Play");
  await button("Pause").waitFor();
  await click("Analyze");
  await maf.getByText("10 accepted · 0 rejected").waitFor();
  await click("Review in editor");
  await dialog.getByText(/Sample filters off · Intake temperature/).waitFor();
  await dialog.locator("tr.limited").first().waitFor();
  for(const name of ["Requested","Stored"])await dialog.getByRole("columnheader",{name}).waitFor();
  await dialog.getByRole("button",{name:"Cancel"}).click();
  await dialog.waitFor({state:"hidden"});
  await click("Pause");
  assert.deepEqual(await readFile(path),expected);
  const closed=page.waitForEvent("close");
  await page.keyboard.press("Control+q").catch(e=>{if(!page.isClosed())throw e;});
  await closed;
  console.log("230 recorded rows, early interval, mixed units, Dyno, ET, AFR, injector, MAF review, Apply, Undo, Redo, exact full BIN, Save and reopen passed.");
});
