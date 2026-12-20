import assert from "node:assert/strict";
import {results, runPilot, scale, selectDemo} from "./pilot.mjs";
import {join} from "node:path";

await runPilot(async page=>{
  const next=page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(6500);
  const app=logger.getByTestId("logger");
  const cdp=await logger.context().newCDPSession(logger);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1024,height:640,deviceScaleFactor:scale,mobile:false});
  const click=name=>app.getByRole("button",{name,exact:true}).click();
  const csv=(name,header,rows)=>({name,mimeType:"text/csv",buffer:Buffer.from([header,...rows.map(r=>r.join(","))].join("\n"))});
  const shot=name=>logger.screenshot({animations:"disabled",path:join(results,"logger-visual-"+name+"-"+scale+".png")});
  await app.getByText("No source connected",{exact:true}).waitFor();
  await shot("idle");
  await click("More sources");
  const choices=app.getByRole("group",{name:"Logger sources"});
  assert.ok(await choices.evaluate(el=>{
    const menu=el.getBoundingClientRect(), button=document.querySelector(".source-picker").getBoundingClientRect();
    return menu.top>=button.bottom && menu.right<=innerWidth && menu.bottom<=innerHeight && menu.left>=0;
  }));
  await shot("sources");
  await logger.keyboard.press("Escape");
  await selectDemo(app);
  for(let i=0;i<4;i++)await click("Step");
  await click("Instruments");
  const modes=app.getByRole("group",{name:"Instrument layout"});
  await modes.waitFor();
  const joins=await modes.getByRole("button").evaluateAll(buttons=>buttons.slice(1).map((b,i)=>
    b.getBoundingClientRect().left-buttons[i].getBoundingClientRect().right));
  assert.ok(joins.length===2 && joins.every(gap=>gap<=0 && gap>=-1.01),"Shared segment borders "+JSON.stringify(joins));
  await shot("instruments");
  const tach=app.getByTestId("gauge-RPM").locator(".tach");
  await tach.locator("g line").waitFor();
  assert.ok(await tach.evaluate(dial=>{
    const needle=dial.querySelector("g line");
    return [...dial.querySelectorAll("text:not(.units)")].every(label=>
      (needle.compareDocumentPosition(label)&Node.DOCUMENT_POSITION_FOLLOWING) &&
      getComputedStyle(label).paintOrder.startsWith("stroke"));
  }),"Graduations must remain legible over the pointer");
  await click("Diagnostics");
  assert.ok(await app.getByRole("columnheader",{name:/Max/}).getByRole("button",{name:"Reset min/max"}).isVisible());
  await shot("diagnostics");
  await app.getByTestId("open-csv").setInputFiles(csv("offset.csv","Time,Engine Speed [RPM] (rpm)",[[10000,800],[10060,900]]));
  await app.getByText("0 / 2 samples",{exact:true}).waitFor();
  await click("Step");
  await click("Step");
  await click("Review");
  await app.getByTestId("logger-plot").getByText("Elapsed time (s)",{exact:true}).waitFor();
  const action=name=>app.getByRole("button",{name,exact:true});
  assert.ok(await action("Combine").isHidden(),"Only one arrangement control in a compact pane");
  const bounds=async name=>(await action(name).boundingBox());
  const plotOptions=await bounds("Plot options…"), exportButton=await bounds("Export");
  assert.ok(Math.abs(plotOptions.x+plotOptions.width-exportButton.x-exportButton.width)<1,"Align right-hand actions");
  await click("Export");
  const exports=app.getByRole("group",{name:"Export graph and data"});
  await exports.waitFor();
  assert.ok(await exports.evaluate(el=>{
    const rect=el.getBoundingClientRect();
    return rect.left>=0 && rect.right<=innerWidth && rect.top>=0 && rect.bottom<=innerHeight;
  }));
  await shot("export");
  await logger.keyboard.press("Escape");
  await exports.waitFor({state:"hidden"});
  const cursors=app.locator(".cursors");
  await cursors.getByText("File time",{exact:true}).waitFor();
  await cursors.getByText("10060 ms",{exact:true}).waitFor();
  await cursors.getByText("0.06 s",{exact:true}).waitFor();
  await click("Plot options…");
  const options=app.getByRole("dialog",{name:"Plot options"});
  await options.getByRole("group",{name:"X axis"}).getByText("Elapsed time (s)").waitFor();
  await options.getByRole("group",{name:"Y axis"}).getByText("rpm",{exact:true}).waitFor();
  await options.getByLabel("Transform").selectOption("derivative");
  await options.getByText("rpm/s",{exact:true}).waitFor();
  await logger.keyboard.press("Escape");
  await app.getByLabel("Graph arrangement").selectOption("Normalized");
  await click("Plot options…");
  await options.getByText("Normalized (%)",{exact:true}).waitFor();
  await logger.keyboard.press("Escape");
  await shot("clock");

  async function checkChart(name){
    const chart=app.getByRole("img",{name});
    await chart.waitFor();
    const visible=await chart.evaluate(svg=>{
      const pane=svg.closest(".pane").getBoundingClientRect(), bounds=svg.getBoundingClientRect();
      return {top:bounds.top-pane.top,bottom:pane.bottom-bounds.bottom,height:bounds.height};
    });
    assert.ok(visible.top>=-1&&visible.bottom>=-1&&visible.height>=140,name+" "+JSON.stringify(visible));
  }
  await click("Dyno");
  assert.ok(Math.abs((await bounds("Power & torque")).x-(await bounds("Record playback")).x)<1);
  await shot("dyno-empty");
  await app.getByTestId("dyno-csv").setInputFiles(csv("pull.csv","Time (msec),RPM,Throttle,Vehicle Speed",
    Array.from({length:31},(_,i)=>[100*i,2100+100*i,100,55+i])));
  await app.getByText("pull.csv",{exact:true}).waitFor();
  await click("Calculate");
  await app.getByTestId("dyno-result").waitFor();
  await click("Runs");
  const runs=await bounds("Runs");
  const popover=app.locator("#dyno-runs");
  assert.ok(Math.abs((await popover.boundingBox()).y - runs.y - runs.height - 4)<1,"Runs opens below its button");
  await shot("runs");
  await click("Save run");
  await app.getByText("Run saved in temporary files.").waitFor();
  assert.ok(await popover.isHidden(),"Saving closes the run menu");
  await checkChart("Estimated wheel power and torque over engine speed");
  assert.ok(await app.getByLabel("Dyno cursor").evaluate(el=>
    el.getBoundingClientRect().bottom<=el.closest(".pane").getBoundingClientRect().bottom+1),"Visible Dyno cursor after save");
  await shot("dyno");
  await click("Diagnostics");
  await app.getByTestId("open-csv").setInputFiles(csv("corrections.csv","Time (msec),P18,P12,P8,P11,P2,P58,E2,P21,E19,E13,E218,E23",
    Array.from({length:9},(_,i)=>[i*1000,1.3+i*.08,30,1800,20,90,14,(i+1)/10,i+2,.2+i/10,.1,1,20])));
  await app.getByTestId("value-P18").waitFor();
  await app.getByLabel("Playback speed").selectOption({label:"4×"});
  await click("Play");
  await app.getByText("End of file",{exact:true}).waitFor();
  let analyzeX;
  for(const [tab,name] of [["MAF","Total fuel trim by MAF voltage"],["Injector","Fuel volume by injector pulse width"]]){
    await click(tab);
    const {x}=await bounds("Analyze");
    if(analyzeX!==undefined)assert.ok(Math.abs(analyzeX-x)<1,"Analyze stays aligned across correction tabs");
    analyzeX=x;
    await click("Analyze");
    await checkChart(name);
    await shot(tab);
  }
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:800,deviceScaleFactor:scale,mobile:false});
  await click("Dyno");
  await shot("dyno-large");
  await page.evaluate(()=>{
    const themes=new BroadcastChannel("editor-theme");
    themes.postMessage({appearance:"Light",uiSize:100});
    themes.close();
  });
  await logger.waitForFunction(()=>getComputedStyle(document.documentElement).colorScheme==="light");
  await click("Recording options");
  const settings=app.getByRole("group",{name:"Recording settings"});
  await settings.getByPlaceholder("Log name").fill("Long file name for checking the status bar ".repeat(3));
  await settings.getByLabel("Trigger channel").selectOption("P8");
  for(const [width,height] of [[1280,800],[540,390]]){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    // Measure the anchored popover after WebView has painted the resized viewport.
    await logger.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    const box=await settings.boundingBox(), opener=await bounds("Recording options");
    assert.ok(box.x>=0 && box.y>=0 && Math.abs(box.x+box.width-opener.x-opener.width)<1 &&
      Math.abs(box.y+box.height-opener.y+4)<1,"Recording options stay above the button "+JSON.stringify({box,opener}));
    assert.ok(await app.locator(".recorder").evaluate(el=>el.scrollWidth<=el.clientWidth+1));
    assert.ok(await settings.evaluate(el=>el.scrollHeight<=el.clientHeight+1),"Trigger condition fits in recording options");
    await shot("options-light-"+width);
  }
  await click("Close recording options");
  await settings.waitFor({state:"hidden"});
});
