import assert from "node:assert/strict";
import {runPilot,scale,selectDemo} from "./pilot.mjs";

// Only the disposable synthetic source. Do not start a hardware connection.
await runPilot(async page=>{
  const next=page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(5000);
  const app=logger.getByTestId("logger");
  const button=name=>app.getByRole("button",{name,exact:true});
  const dock=app.getByRole("region",{name:"Channels",exact:true});
  const filter=app.getByLabel("Filter channels");
  const cdp=await logger.context().newCDPSession(logger);
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:800,deviceScaleFactor:scale,mobile:false});
  await app.getByText("No source connected",{exact:true}).waitFor();
  assert.ok(await button("Start File Logging").isDisabled());
  assert.ok(await button("Play").isHidden());
  assert.ok(await app.getByRole("checkbox",{name:/^Poll /}).count()===0);
  await logger.keyboard.press("F1");
  await button("More sources").click();
  await button("Demo data").waitFor();
  await logger.keyboard.press("Escape");
  assert.ok(await button("More sources").evaluate(el=>el===document.activeElement));
  await selectDemo(app);
  await filter.waitFor();
  assert.equal(await app.evaluate(el=>el.dispatchEvent(new MouseEvent("contextmenu",{bubbles:true,cancelable:true}))),false,"Suppress the WebView menu in Logger");
  assert.equal(await app.locator(".identity bdi").innerText(),"Demo · Simulated data");
  const panel=button("Channels");
  const appearance=()=>panel.evaluate(el=>[getComputedStyle(el).backgroundColor,el.querySelector("svg path:last-child")?.getAttribute("d")]);
  const on=await appearance();
  assert.equal(await panel.getAttribute("aria-expanded"),"true");
  await panel.click();
  await dock.waitFor({state:"hidden"});
  assert.equal(await panel.getAttribute("aria-expanded"),"false");
  await panel.evaluate(el=>Promise.all(el.getAnimations().map(a=>a.finished)));
  const off=await appearance();
  assert.ok(on[0]!==off[0] && on[1]!==off[1],"Color and icon both indicate visibility");
  await panel.click();
  await dock.waitFor();
  await filter.fill("not-a-real-channel");
  await dock.getByText("No matching channels",{exact:true}).waitFor();
  await filter.fill("RPM");
  for(const action of ["Poll","Diagnostics","Review","Instruments"]){
    const checkbox=dock.getByRole("checkbox",{name:action+" RPM",exact:true});
    const hit=await checkbox.evaluate(el=>{
      const box=el.closest("label")?.getBoundingClientRect()??el.getBoundingClientRect();
      return Math.min(box.width,box.height);
    });
    assert.ok(hit>=28,action+" needs a 28 px hit area");
  }
  const review=dock.getByLabel("Review RPM",{exact:true});
  await review.focus();
  await logger.keyboard.press("Space");
  await dock.locator('input[aria-label="Review RPM"]:enabled:not(:checked)').waitFor();
  await review.check();
  await dock.locator('input[aria-label="Review RPM"]:enabled:checked').waitFor();
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:900,height:600,deviceScaleFactor:scale,mobile:false});
  await dock.waitFor({state:"hidden"});
  const diagnostics=button("Diagnostics");
  await diagnostics.focus();
  for(const key of ["Escape","F11","Tab"]){
    await logger.keyboard.press("F11");
    await filter.waitFor();
    assert.ok(await filter.evaluate(el=>el===document.activeElement));
    assert.equal(await filter.inputValue(),"RPM");
    if(key==="Tab")await dock.getByRole("checkbox").last().focus();
    await logger.keyboard.press(key);
    await dock.waitFor({state:"hidden"});
    assert.ok(await diagnostics.evaluate(el=>el===document.activeElement));
  }
  await cdp.send("Emulation.setDeviceMetricsOverride",{width:1280,height:800,deviceScaleFactor:scale,mobile:false});
  await dock.waitFor();
  const recording=app.getByTestId("recording-status");
  assert.equal(await recording.getAttribute("aria-atomic"),"false");
  await button("Review").click();
  const exportButton=button("Export");
  assert.ok(await exportButton.isDisabled(),"No graph or samples to export yet");
  const tabs=app.locator(".switcher button");
  const widths=await tabs.evaluateAll(items=>items.map(b=>b.offsetWidth));
  assert.ok(Math.max(...widths)-Math.min(...widths)<=1);
  assert.ok(await tabs.evaluateAll(items=>items.every(b=>b.title===b.innerText)));
  assert.ok(await tabs.last().evaluate(b=>Math.abs(b.getBoundingClientRect().right-b.parentElement.getBoundingClientRect().right)<1));
  assert.equal(await app.getByLabel("Graph arrangement").locator('option[value="Compare"]').innerText(),"Comparison overlay");
  for(let i=0;i<8;i++)await button("Step").click();
  await app.getByText("8 samples",{exact:true}).waitFor();
  const combineWidth=await button("Combine").evaluate(el=>el.offsetWidth);
  await button("Combine").click();
  assert.equal(await button("Split").evaluate(el=>el.offsetWidth),combineWidth);
  assert.equal(await app.getByLabel("Graph arrangement").inputValue(),"Combined");
  await button("Split").click();
  assert.equal(await app.getByLabel("Graph arrangement").inputValue(),"Split");
  await app.getByLabel("Graph arrangement").selectOption("Normalized");
  const plot=app.getByTestId("logger-plot");
  await plot.locator(".key-marker").nth(5).waitFor();
  const keys=await plot.locator(".plot-key").count();
  assert.equal(keys,6);
  assert.equal(await plot.locator("svg .trace-marker").count(),keys);
  assert.equal(await plot.locator(".key-marker").count(),keys);
  await app.evaluate(root=>{
    window.copies=[];
    Object.defineProperty(navigator,"clipboard",{value:{
      writeText:async text=>{
        // Samples and resizes can change the ticks. Capture the display in
        // the same call that receives the SVG, before the next render.
        const labels=[...root.querySelectorAll(".viewport .tick,.viewport .legend-label.mono")];
        window.copiedPlot={
          text,
          displayed:labels.map(el=>[el.textContent,el.dataset.anchor]),
          fonts:labels.map(el=>getComputedStyle(el).fontFamily),
          readings:labels.filter(el=>el.classList.contains("legend-label")).length
        };
      },
      write:async ([item])=>{
        const image=await item.getType("image/png");
        window.copies.push(new Uint8Array(await image.arrayBuffer()));
      }
    }});
  });
  await exportButton.focus();
  await logger.keyboard.press("Enter");
  await logger.keyboard.press("Tab");
  assert.ok(await button("Copy SVG").evaluate(el=>el===document.activeElement));
  await logger.keyboard.press("Escape");
  await button("Copy SVG").waitFor({state:"hidden"});
  assert.ok(await exportButton.evaluate(el=>el===document.activeElement));
  await exportButton.click();
  await button("Copy SVG").click();
  await button("Copy SVG").waitFor({state:"hidden"});
  await logger.waitForFunction(()=>window.copiedPlot);
  const {displayed,fonts,readings,exported}=await logger.evaluate(()=>{
    const {text,...display}=window.copiedPlot;
    const svg=new DOMParser().parseFromString(text,"image/svg+xml");
    const exported=[...svg.querySelectorAll("text")]
      .filter(el=>el.getAttribute("font-family")?.includes("JetBrains Mono"))
      .map(el=>[el.textContent,el.getAttribute("text-anchor")]);
    return {...display,exported};
  });
  assert.equal(readings,keys,"Each plotted channel has a monospaced reading");
  assert.ok(fonts.length>keys&&fonts.every(font=>font.includes("JetBrains Mono")));
  assert.deepEqual(exported,displayed,"Exported monospaced ticks and readings match the display at copy time");
  for(let i=1;i<=2;i++){
    await plot.click({button:"right"});
    await logger.getByRole("menuitem",{name:"Copy PNG",exact:true}).click();
    await logger.waitForFunction(n=>window.copies.length===n,i);
  }
  assert.ok(await logger.evaluate(()=>{
    const [a,b]=window.copies;
    return a.length>0 && a.length===b.length && a.every((byte,i)=>byte===b[i]);
  }),"Repeated PNG exports of the same graph must be byte-identical");
  await button("Diagnostics").click();
  await button("End demo").click();
  await app.getByText("No source connected",{exact:true}).waitFor();
  assert.ok(await app.getByTestId("value-RPM").isHidden());
  assert.ok(await button("Play").isHidden());
  assert.ok(await button("Start File Logging").isDisabled());
});
