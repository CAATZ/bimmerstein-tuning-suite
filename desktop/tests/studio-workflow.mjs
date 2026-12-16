import assert from "node:assert/strict";
import {join} from "node:path";
import {runPilot,results,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cdp=await page.context().newCDPSession(page);
  const studio=page.getByRole("dialog",{name:"Map Studio",exact:true});
  const button=name=>studio.getByRole("button",{name,exact:true});
  const cell=i=>studio.getByTestId("analysis-"+i);
  async function cursorAt(row,col,panes=1){
    assert.equal(await cell(row*16+col).getAttribute("tabindex"),"0","Active Studio cell");
    const headers=await studio.locator(".panes table").evaluateAll(tables=>tables.map(table=>[
      [...table.querySelectorAll("tbody th.crosshair")].map(th=>th.parentElement.sectionRowIndex),
      [...table.querySelectorAll("thead th.crosshair")].map(th=>th.cellIndex-1)
    ]));
    assert.deepEqual(headers,Array(panes).fill([[row],[col]]),"Each grid highlights the cursor row and column");
  }
  const settle=()=>page.evaluate(async()=>{
    await document.fonts.ready;
    for(let i=0;i<3;i++)await new Promise(requestAnimationFrame);
  });
  async function resize(width,height){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await settle();
  }
  const capture=name=>page.screenshot({path:join(results,"studio-"+name+"-"+scale+".png")});
  async function fits(){
    await settle();
    const metrics=await studio.locator(".scroll").evaluateAll(list=>list.map(el=>{
      const cell=el.querySelector("tbody tr:last-child td:last-child");
      const r=cell.getBoundingClientRect();
      return [el.scrollWidth-el.clientWidth,el.scrollHeight-el.clientHeight,
        document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)===cell];
    }));
    assert.ok(metrics.length);
    for(const m of metrics)assert.deepEqual(m,[0,0,true],"Final cell in view without scrolling");
    assert.equal(await button("Fit").getAttribute("aria-pressed"),"true");
    return button("Reset zoom").innerText();
  }
  await resize(1280,800);
  await page.getByTestId("table-2-0").click();
  await page.getByTestId("cell-3-5").click();
  await page.keyboard.press("Control+Shift+m");
  await cell(255).waitFor();
  const opening=await fits();
  await cursorAt(3,5);
  await capture("open");
  assert.ok(await button("Set value…").isDisabled());
  await button("Zoom in").click();
  const manual=await button("Reset zoom").innerText();
  await resize(1000,670);
  assert.equal(await button("Reset zoom").innerText(),manual);
  await cell(53).press("Control+0");
  assert.equal(await button("Reset zoom").innerText(),"100%");
  await button("Fit").click();
  await fits();
  await button("Hide options").click();
  await fits();
  await button("Show options").click();
  await resize(1280,800);
  assert.equal(await fits(),opening);
  const sourceAxes=await studio.getByRole("grid",{name:"Source"}).locator("th").allTextContents();
  await button("MAF scaling").click();
  await studio.locator("thead th[scope=col]").filter({hasText:"V"}).waitFor();
  await cursorAt(3,5);
  await button("Resample axes").click();
  await cursorAt(3,5);
  await cell(53).click();
  await page.keyboard.press("Shift+ArrowLeft");
  await cursorAt(3,4);
  assert.equal(await studio.locator("td[aria-selected=true]").count(),2);
  await cell(0).click();
  await cell(17).click({modifiers:["Shift"]});
  await cursorAt(1,1);
  await button("Use Region").click();
  await button("Use full source").click();
  await studio.getByText("Full source",{exact:false}).first().waitFor();
  await capture("resample");
  await button("Edit cells").click();
  await cell(0).click();
  await button("Set value…").click();
  const adjust=page.getByRole("dialog",{name:"Adjust selected cells"});
  await adjust.getByRole("textbox").fill("5");
  await adjust.getByRole("textbox").press("Enter");
  await cell(0).filter({hasText:"5.00"}).waitFor();
  await button("Preview").click();
  await studio.getByRole("grid",{name:"Result"}).waitFor();
  await fits();
  await cell(0).dblclick();
  await studio.getByLabel("Local cell").fill("6");
  await studio.getByLabel("Local cell").press("Enter");
  await cell(0).filter({hasText:"6.00"}).waitFor();
  assert.equal(await button("Preview").count(),0,"A second Preview must not silently discard edits");
  const comparison=studio.getByRole("group",{name:"Cell comparison"});
  assert.deepEqual(await comparison.locator("dd").allTextContents(),["0.00","5.00","6.00","+6.00"]);
  await capture("edited");
  await button("View differences").click();
  await fits();
  assert.equal(Number(await cell(0).innerText()),6);
  await cell(37).click();
  await page.keyboard.press("ArrowDown");
  await cursorAt(3,5);
  await button("Back to result").click();
  await cursorAt(0,0);
  assert.equal(await cell(0).getAttribute("aria-selected"),"true","Result retains its own selection");
  await studio.getByLabel("Plot",{exact:true}).selectOption("Split");
  assert.deepEqual(await studio.getByRole("table",{name:"Source reference"}).locator("th").allTextContents(),
    sourceAxes,"Leaving MAF scaling must restore the table axes on the source side of Split");
  await fits();
  await capture("split");
  await cell(0).click();
  const source=studio.getByRole("table",{name:"Source reference"});
  await source.evaluate(el=>el.addEventListener("contextmenu",e=>window.studioMenuBlocked=e.defaultPrevented,{once:true}));
  await source.locator("td").nth(1).click({button:"right"});
  assert.equal(await page.evaluate(()=>window.studioMenuBlocked),true,"A right-click in Studio must not open WebView commands");
  assert.equal(await cell(0).getAttribute("aria-selected"),"true","Right-click on the reference preserves selection");
  const menu=studio.getByRole("menu");
  await menu.getByRole("menuitem",{name:"Switch to this layer"}).waitFor();
  assert.equal(await menu.getByRole("menuitem",{name:/Paste|Undo|Edit value/}).count(),0);
  await page.keyboard.press("Escape");
  await menu.waitFor({state:"hidden"});
  await page.evaluate(()=>Object.defineProperty(navigator,"clipboard",{configurable:true,value:{
    writeText:async text=>window.copied=text
  }}));
  await source.locator("td").first().click({button:"right"});
  await menu.getByRole("menuitem",{name:"Copy selection"}).click();
  assert.equal(await page.evaluate(()=>window.copied),"[Selection3D]\n5.00","Reference copy must use Source, not the active Result");
  await cell(0).click({button:"right"});
  await menu.getByRole("menuitem",{name:"Copy selection"}).click();
  assert.equal(await page.evaluate(()=>window.copied),"[Selection3D]\n6.00");
  await button("Source · View").press("Shift+F10");
  await menu.getByRole("menuitem",{name:"Switch to this layer"}).click();
  await studio.getByRole("grid",{name:"Source"}).waitFor();
  assert.equal(await cell(0).innerText(),"5.00");
  await button("Result").click();
  await source.locator("td").nth(1).click();
  assert.equal(await cell(1).getAttribute("aria-selected"),"true");
  await cursorAt(0,1,2);
  await cell(1).press("ArrowDown");
  await cursorAt(1,1,2);
  const layers=studio.getByRole("group",{name:"View"}).getByRole("button");
  const widths=()=>layers.evaluateAll(items=>items.map(item=>item.getBoundingClientRect().width));
  const originalWidths=await widths();
  await button("Source").click();
  assert.deepEqual(await widths(),originalWidths,"Choosing another Studio layer keeps all tab widths stable");
  await button("Result").click();
  assert.equal(await button("Hide options").getAttribute("title"),"Hide options");
  await button("Reset zoom").click();
  const direction=()=>studio.locator(".panes").evaluate(el=>getComputedStyle(el).flexDirection);
  await resize(720,930);
  const stacked=await direction();
  await resize(1400,630);
  const wide=await direction();
  assert.notEqual(wide,stacked);
  for(const [w,h,expected] of [[720,930,stacked],[1400,630,wide]]){
    await resize(w,h);
    assert.equal(await direction(),expected);
    assert.equal(await button("Reset zoom").innerText(),"100%");
    const order=await studio.locator(".line.bar :is(button:enabled,select:enabled)").evaluateAll(items=>
      items.map(item=>{
        const r=item.getBoundingClientRect();
        return {x:r.left,y:r.top+r.height/2};
      }));
    for(const [i,p] of order.entries())if(i){
      const previous=order[i-1];
      assert.ok(p.y>previous.y+2 || (Math.abs(p.y-previous.y)<=2 && p.x>previous.x),"Tab order follows rows");
    }
    assert.ok(await studio.locator(".line.bar").evaluate(bar=>bar.scrollWidth<=bar.clientWidth+1));
    await button("Paste").press("Tab");
    if(await button("Fine −").isEnabled()){
      for(const name of ["Fine −","Fine +","Coarse −","Coarse +"]){
        assert.ok(await button(name).evaluate(el=>document.activeElement===el));
        await page.keyboard.press("Tab");
      }
    }
    assert.ok(await studio.getByLabel("Plot",{exact:true}).evaluate(el=>document.activeElement===el));
  }
  await button("Apply to table").click();
  await studio.getByRole("grid",{name:"Source"}).waitFor();
  await button("Close").click();
  await page.getByTestId("cell-0-0").filter({hasText:"6.00"}).waitFor();
  await page.keyboard.press("Control+z");
  await page.getByTestId("cell-0-0").filter({hasText:"0.00"}).waitFor();
  console.log("Studio first fit, task selection, local edit, result revision, comparison and apply passed.");
});
