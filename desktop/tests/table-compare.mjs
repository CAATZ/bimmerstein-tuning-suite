import assert from "node:assert/strict";
import {mkdtempDisposable,writeFile,readFile} from "node:fs/promises";
import {join} from "node:path";
import {runPilot,results,scale,showTable} from "./pilot.mjs";

async function toggleNarrowPanel(page,name){
  const button=page.getByRole("button",{name,exact:true});
  if(await button.isVisible())await button.click();
}

async function compareAction(page,name){
  await page.locator(".frame.active").getByRole("button",{name:"Compare ▾"}).click();
  const toggle=["Show Local Changes","Values","Percent","Absolute"].includes(name);
  await page.getByRole(toggle?"menuitemcheckbox":"menuitem",{name,exact:true}).click();
}

const geometry=cell=>cell.evaluate(td=>{
  const grid=td.closest("table"),scroll=grid.parentElement;
  const {width,height}=grid.getBoundingClientRect();
  return {width,height,columns:[...grid.rows[0].cells].map(th=>th.offsetWidth),
    rows:[...grid.rows].map(row=>row.offsetHeight),font:getComputedStyle(td).fontSize,
    zoom:td.closest(".frame").querySelector('[aria-label="Reset grid zoom"]').textContent,
    x:scroll.scrollLeft,y:scroll.scrollTop};
});

async function singleLine(cell,expected){
  const text=await cell.innerText();
  assert.match(text,expected);
  assert.ok(await cell.evaluate(el=>el.scrollWidth<=el.clientWidth &&
    (!el.firstElementChild || getComputedStyle(el.firstElementChild).fontSize===getComputedStyle(el).fontSize)),
    "Comparison must fit at the ordinary value font");
}

await runPilot(async page=>{
  page.setDefaultTimeout(3500);
  const cell=page.getByTestId("cell-0-1");
  const compare=name=>compareAction(page,name);
  await cell.click();
  const button=name=>page.getByRole("button",{name,exact:true});
  const show=page.getByLabel("Comparison value");
  const original=await cell.innerText();
  const togglePair=async()=>{
    if(await button("Pair windows").isVisible())return button("Pair windows").click();
    await button("Compare menu").click();
    await button(await show.isVisible()?"Unpair windows":"Pair matching tables").click();
  };
  await togglePair();
  await show.waitFor();
  const size=await geometry(cell);
  await show.selectOption("Difference");
  assert.deepEqual(await geometry(cell),size,"Absolute must keep the grid geometry and Fit zoom");
  await singleLine(cell,/^-59(\.3|\.25)?$/);
  assert.match(await cell.getAttribute("title"),/Δ -59\.25/);
  await show.selectOption("Values");
  assert.equal(await cell.innerText(),original);
  assert.equal(await cell.getAttribute("data-direction"),"down");
  assert.equal(await page.getByTestId("cell-0-0").getAttribute("data-direction"),null);
  await compare("Percent");
  assert.equal(await show.inputValue(),"Percent");
  await singleLine(cell,/^-(118|117\.9|117\.91)%$/);
  assert.deepEqual(await geometry(cell),size);
  assert.match(await cell.getAttribute("title"),/Current -9.*Source.*50\.25.*-117\.91/);
  await toggleNarrowPanel(page,"Inspector");
  assert.match(await page.locator("aside").innerText(),/-117\.91/);
  await toggleNarrowPanel(page,"Inspector");
  await button("Compare menu").click();
  await button("Absolute").click();
  assert.equal(await show.inputValue(),"Difference");
  await singleLine(cell,/^-59(\.3|\.25)?$/);
  await show.selectOption("Source");
  assert.equal(await cell.innerText(),"50.25");
  assert.deepEqual(await geometry(cell),size);
  await show.selectOption("Percent");
  await compare("Show Local Changes");
  const summary=page.getByText("No local changes",{exact:true});
  await summary.waitFor();
  assert.equal(await page.locator(".frame").count(),2);
  const cdp=await page.context().newCDPSession(page);
  for(const [width,height] of [[500,350],[540,390]]){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:2,mobile:false});
    await page.waitForFunction(w=>innerWidth===w,width);
    // Allow the window and the responsive toolbars to finish the resize.
    await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
    assert.ok(await summary.evaluate(el=>{
      const box=el.getBoundingClientRect();
      return box.left>=0 && box.right<=innerWidth && box.width>0 && el.clientWidth>=el.scrollWidth;
    }),"The explanation must fit beside the comparison selector");
    assert.equal(await cell.evaluate(el=>getComputedStyle(el).opacity),"1");
    if(width===500)await page.screenshot({path:join(results,"compact-pair-"+scale+".png"),scale:"css"});
  }
  await cdp.send("Emulation.clearDeviceMetricsOverride");
  // Only the second cell differs between BINs. Local navigation must ignore it.
  const first=page.getByTestId("cell-0-0"), last=page.getByTestId("cell-1-1");
  const jump=async(direction,target)=>{
    await button(direction+" difference").click();
    assert.equal(await target.getAttribute("aria-current"),"true",direction+" difference should follow the displayed baseline");
  };
  await first.click();
  assert.ok(await button("Next difference").isDisabled() && await button("Previous difference").isDisabled(),
    "A source-only difference cannot be visited while showing local changes");
  assert.equal(await first.getAttribute("aria-current"),"true");
  await first.press("PageUp");
  await page.locator('[data-testid="cell-0-0"][title*="+4.545"]').waitFor();
  await last.click();
  await jump("Previous",first);
  await jump("Next",first);
  await page.keyboard.press("Control+z");
  await summary.waitFor();
  const axis=page.getByTestId("x-0");
  await axis.press("F2");
  await axis.locator("input").fill("1632");
  await axis.locator("input").press("Enter");
  await page.getByText("Local axis changes only",{exact:true}).waitFor();
  await first.click();
  await jump("Next",axis);
  assert.equal(await page.getByRole("status",{name:"Local changes"}).innerText(),"1 / 1");
  await page.keyboard.press("Control+z");
  await summary.waitFor();
  await compare("Show Local Changes");
  await first.click();
  await jump("Next",cell);
  assert.equal(await show.inputValue(),"Percent");
  await singleLine(cell,/^-(118|117\.9|117\.91)%$/);
  await togglePair();
  await button("Compare menu").click();
  assert.ok(await button("Absolute").isDisabled() && await button("Percent").isDisabled());
  await page.keyboard.press("Escape");
  console.log("Paired menus, Inspector and temporary local comparisons passed.");
});

await runPilot(async page=>{
  page.setDefaultTimeout(3500);
  const cell=page.getByTestId("cell-0-1");
  const original=await cell.innerText();
  const key=name=>page.keyboard.press(name);
  const delta=async text=>page.locator('[data-testid="cell-0-1"][title*="'+text+'"]').waitFor();
  await cell.click();
  const compare=name=>compareAction(page,name);
  const size=await geometry(cell);
  await compare("Show Local Changes");
  assert.equal(await cell.innerText(),original);
  assert.deepEqual(await geometry(cell),size);
  await compare("Absolute");
  await delta("Δ 0");
  await key("PageUp");
  await delta("+0.75");
  await singleLine(cell,/^\+0\.75$/);
  const changed=await geometry(cell);
  await compare("Percent");
  await delta("+8.3333");
  await singleLine(cell,/^\+8\.3{1,4}%$/);
  assert.deepEqual(await geometry(cell),changed);
  await key("F2");
  assert.equal(await cell.locator("input").inputValue(),"-8.25");
  await key("Escape");
  await compare("Values");
  assert.equal(await cell.innerText(),"-8.25");
  assert.equal(await cell.getAttribute("data-direction"),"up");
  assert.deepEqual(await geometry(cell),changed);
  await key("Control+z");
  await delta("0%");
  await compare("Absolute");
  await compare("Compare To Table…");
  const picker=page.getByRole("dialog");
  const list=picker.getByRole("listbox");
  assert.match(await picker.innerText(),/this BIN or another open BIN/);
  assert.ok(await list.locator('option[value="0:0"]').isDisabled());
  await list.selectOption("1:0");
  await picker.getByRole("button",{name:"OK",exact:true}).click();
  await delta("-59.25");
  assert.deepEqual(await geometry(cell),size);
  await compare("Values");
  assert.equal(await cell.innerText(),original);
  await compare("Absolute");
  await compare("Show Local Changes");
  await delta("Δ 0");
  await compare("Show Local Changes");
  await delta("-59.25");
  await singleLine(cell,/^-59(\.3|\.25)?$/);
  assert.deepEqual(await geometry(cell),size);
  assert.equal(await page.locator(".frame").count(),1);
  await toggleNarrowPanel(page,"ROMs");
  await page.getByTestId("table-1-0").click();
  await cell.filter({hasText:"50.25"}).click();
  await key("PageUp");
  await cell.filter({hasText:"51.00"}).waitFor();
  await showTable(page,0,0);
  await delta("-60");
  await compare("Clear overlay");
  assert.equal(await cell.getAttribute("title"),"-9 deg · raw 20");
  await showTable(page,1,0);
  await cell.filter({hasText:"51.00"}).waitFor();
  await key("Control+z");
  await cell.filter({hasText:"50.25"}).waitFor();
  console.log("Revert, percent and live cross-ROM comparisons passed.");
});

// Compare a table that was never opened in a different section of the same file.
await using dir=await mkdtempDisposable(join(results,"Compare sections "));
const defs=["whole.xml","cal.xml"].map(name=>join(dir.path,name));
const bin=join(dir.path,"Two sections.bin");
const bytes=Buffer.alloc(0x40000);
bytes.write("OK",0x14010);
bytes.set([4,8],0x14020);
bytes.set([2,0],0x20000);
await writeFile(bin,bytes);
for(const [index,path] of defs.entries()){
  const full=index===0;
  await writeFile(path,`<rom><romid><xmlid>DUAL</xmlid><submodel>MS41.1</submodel>
    <internalidstring>OK</internalidstring><internalidaddress>${full?"14010":"10"}</internalidaddress>
    <filesize>${full?"256kb":"24kb"}</filesize></romid>
    <table type="1D" sizex="2" category="Fuel" name="Shared" storageaddress="${full?"20000":"20"}"/>
    ${full?'<table type="1D" name="Smaller" storageaddress="20005"/>':""}</rom>`);
}
await writeFile(join(dir.path,"settings.json"),JSON.stringify({definitions:defs}));
await runPilot(async page=>{
  page.setDefaultTimeout(4000);
  const cell=page.getByTestId("cell-0-0");
  const second=page.getByTestId("cell-0-1");
  await toggleNarrowPanel(page,"ROMs");
  await page.getByRole("navigation",{name:"Open ROMs"}).getByRole("searchbox").fill("Shared");
  await page.getByTestId("table-0-0").click();
  await cell.filter({hasText:"4"}).waitFor();
  const compare=name=>compareAction(page,name);
  await compare("Compare To Table…");
  const dialog=page.getByRole("dialog");
  const list=dialog.getByRole("listbox");
  const smaller=list.locator("option").filter({hasText:"Smaller"});
  assert.ok(await smaller.isDisabled());
  const all=dialog.getByRole("checkbox",{name:"Show all shapes"});
  await all.check();
  assert.ok(await smaller.isEnabled());
  assert.ok(await list.locator('option[value="0:0"]').isDisabled());
  await all.uncheck();
  await list.selectOption("0:1");
  await page.screenshot({path:join(results,"section-picker-"+scale+".png")});
  await dialog.getByRole("button",{name:"OK",exact:true}).click();
  await page.locator('[data-testid="cell-0-0"][title*="Δ +2"]').waitFor();
  await compare("Percent");
  assert.match(await cell.getAttribute("title"),/\+100%/);
  await singleLine(cell,/^\+100%?$/);
  await singleLine(second,/^(From zero|n\/a|∅)$/);
  assert.match(await second.getAttribute("title"),/From zero/);
  assert.match(await second.getAttribute("style"),/repeating-linear-gradient/);
  await page.screenshot({path:join(results,"section-delta-"+scale+".png")});
  await compare("Compare To Table…");
  await all.check();
  await list.selectOption("0:2");
  await dialog.getByRole("button",{name:"OK",exact:true}).click();
  await page.locator('[data-testid="cell-0-1"][title*="No matching cell"]').waitFor();
  assert.match(await second.getAttribute("aria-label"),/No matching cell/);
  await second.click();
  await toggleNarrowPanel(page,"Inspector");
  await page.getByText(/No matching cell/).first().waitFor();
  assert.equal(await page.locator(".frame").count(),1);
  console.log("Cross-section picker, shape filter and zero reference passed.");
},["--open",bin],dir.path);
assert.deepEqual(await readFile(bin),bytes);
