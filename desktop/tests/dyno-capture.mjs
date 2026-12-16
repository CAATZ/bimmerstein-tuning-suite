import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(7000);
  const app=logger.getByTestId("logger");
  await app.waitFor();
  const cdp=await logger.context().newCDPSession(logger);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:920,height:620,deviceScaleFactor:scale,mobile:false});
  const button=name=>app.getByRole("button",{name,exact:true});
  const click=name=>button(name).click();

  // Idle, 230 full-throttle readings, then coast beyond the quarter mile.
  // A delayed last row keeps playback open so EOF cannot finish either capture.
  const rows=Array.from({length:701},(_,i)=>[i*10,i?Math.min(5600,2100+15*(i-1)):900,
    i>0 && i<=230?100:0,Math.min(150,1.5*i)].join(","));
  const header="Time (msec),RPM [P8] (rpm),Throttle [P13] (%),Speed [P9] (mph)";
  await app.getByTestId("open-csv").setInputFiles({name:"capture.csv",mimeType:"text/csv",
    buffer:Buffer.from([header,...rows,"120000,900,0,0"].join("\n"))});
  const ready=app.getByText("0 / 702 samples",{exact:true});
  await ready.waitFor();
  await app.getByLabel("Playback speed").selectOption("4");
  // A prior Review range must survive cancellation but not replace a completed pull.
  await click("Review");
  await click("Full recording");
  await app.getByLabel("From row").fill("2");
  await app.getByLabel("To row").fill("13");
  await click("Show range");
  await app.getByText("12 rows",{exact:true}).waitFor();
  await click("Analyze selection…");
  await app.getByRole("dialog",{name:"Analyze selection"}).getByRole("button",{name:"Dyno + ET"}).click();
  if(await button("Channels").getAttribute("aria-expanded")==="true")await click("Channels");
  await click("Start capture");
  await click("Cancel capture");
  await button("Clear selection").waitFor();
  await click("Start capture");
  await button("Stop capture").waitFor();
  assert.ok(await app.getByRole("group",{name:"Dyno settings"}).isHidden(),
    "Capture keeps the active controls visible without the disabled settings");
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:540,height:390,deviceScaleFactor:scale,mobile:false});
  for(const name of ["Stop capture","Cancel capture"]){
    assert.ok(await button(name).evaluate(el=>{
      const r=el.getBoundingClientRect();
      return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===el;
    }),name+" must stay reachable in the compact view");
  }
  await logger.screenshot({path:join(results,"capture-compact-"+scale+".png")});
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:920,height:620,deviceScaleFactor:scale,mobile:false});
  await logger.screenshot({path:join(results,"dyno-capture-"+scale+".png")});
  await click("Diagnostics");
  await click("Play");
  await app.getByText("701 / 702 samples",{exact:true}).waitFor();
  await click("Dyno");
  await app.getByTestId("dyno-result").waitFor();
  await app.getByText(/230 captured readings/).first().waitFor();
  assert.ok(await button("Pause").isVisible(),"Throttle lift finishes the pull while replay continues");
  await app.getByLabel("Gear",{exact:true}).fill("1.5");
  await click("Calculate");
  const estimate=app.getByText(/Offline estimate.*gear 1\.5/);
  assert.match(await estimate.innerText(),/230 captured readings/,"Recalculation should use the captured pull");
  assert.equal(await button("Clear selection").count(),0);
  await click("Runs");
  await button("Open run…").waitFor();
  await button("Save run").focus();
  await logger.keyboard.press("Escape");
  await button("Save run").waitFor({state:"hidden"});
  assert.ok(await button("Runs").evaluate(el=>el===document.activeElement));
  await click("Reference");
  await button("Set as reference").waitFor();
  await logger.keyboard.press("Escape");
  await logger.screenshot({path:join(results,"dyno-recalculated-"+scale+".png")});
  await click("AFR");
  await app.getByText(/capture\.csv · rows 2–13/).waitFor();
  await click("Dyno");
  assert.equal(await button("Clear selection").count(),0);

  await click("Choose source");
  await click("Stop replay");
  await click("Restart replay");
  await ready.waitFor();
  const previous=await app.getByTestId("dyno-result").innerText();
  await click("Start capture");
  await click("Step");
  await click("Step");
  await click("Stop capture");
  await app.getByText(/Too few full-throttle samples/).waitFor();
  assert.equal(await app.getByTestId("dyno-result").innerText(),previous);
  await click("Choose source");
  await click("Stop replay");
  await click("Restart replay");
  await ready.waitFor();
  await click("Elapsed time");
  await click("Start capture");
  await click("Play");
  await app.getByRole("row").filter({hasText:"1320 ft"}).getByText("150.0 mph").waitFor();
  await app.getByRole("row").filter({hasText:"0–60 mph"}).getByText("0.40 s").waitFor();
  assert.ok(await button("Pause").isVisible(),"Distance finishes ET while replay continues");
  await click("Choose source");
  await click("Stop replay");

  await click("Power & torque");
  await app.getByTestId("dyno-csv").setInputFiles({name:"wrong-units.csv",mimeType:"text/csv",
    buffer:Buffer.from([header.replace("(rpm)","(Hz)"),...rows].join("\n"))});
  await app.getByText("wrong-units.csv",{exact:true}).waitFor();
  await click("Calculate");
  await app.getByText(/Power requires P8 in rpm and P13 in percent/).waitFor();
  assert.equal(await app.getByTestId("dyno-result").innerText(),previous);
});
