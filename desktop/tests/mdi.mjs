import assert from "node:assert/strict";
import { join } from "node:path";
import { runPilot, results, scale } from "./pilot.mjs";

await runPilot(async page => {
  page.setDefaultTimeout(4500);
  const id = name => page.getByTestId(name);
  const win = id("window-0-0");
  const utility = id("window-0-1");
  const box = el => el.boundingBox();
  const capture = name => page.screenshot({path:join(results,"mdi-"+scale+"-"+name+".png")});
  const afterLayout = () => page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r))));
  });
  const cdp = await page.context().newCDPSession(page);
  async function resize(width,height,font="87.5%"){
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(size=>document.documentElement.style.fontSize=size,font);
    await afterLayout();
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth && document.documentElement.scrollHeight<=innerHeight));
    return box(win);
  }
  const drag = async (el,dx,dy) => {
    const b=await box(el);
    await page.mouse.move(b.x+b.width/2,b.y+b.height/2);
    await page.mouse.down();
    await page.mouse.move(b.x+b.width/2+dx,b.y+b.height/2+dy,{steps:6});
    await page.mouse.up();
    await afterLayout();
  };
  await win.waitFor();
  // Check the legacy movable layout independently of the new automatic default.
  await resize(1280,740);
  await page.getByRole("button",{name:"Freeform",exact:true}).click();
  await afterLayout();
  const initial = await box(win);
  console.log("CAL1 logical bounds",initial);
  // At 1280×740 the responsive docks leave the 618px preferred frame intact.
  // Frozen Python used x=374, width=604 and 10px extra for horizontal overflow.
  for(const [name,want] of Object.entries({x:293,y:162,width:618,height:297}))
    assert.ok(Math.abs(initial[name]-want)<=3,name+" drift "+initial[name]);
  await capture("cal1");
  const row=async()=> (await box(id("cell-0-0"))).height;
  const settings=async(density,size,apply=true)=>{
    await page.getByRole("button",{name:"Settings",exact:true}).click();
    const dialog=page.getByRole("dialog");
    await dialog.getByLabel("Table Density").selectOption({label:density});
    await dialog.getByLabel("Base Value Font Size").fill(String(size));
    await dialog.getByRole("button",{name:apply?"OK":"Cancel",exact:true}).click();
    await afterLayout();
  };
  // Compare row density at a fixed zoom, independently of automatic Fit.
  await win.getByRole("button",{name:"Reset grid zoom",exact:true}).click();
  await afterLayout();
  assert.equal(await row(),32);
  const fitTools=()=>page.getByRole("toolbar",{name:"Table"}).evaluate(el=>{
    const right=el.getBoundingClientRect().right;
    const actions=el.querySelectorAll("button,input,select");
    return Array.from(actions).filter(a=>a.getBoundingClientRect().right>right+.5).map(a=>a.title);
  });
  await resize(800,560);
  assert.deepEqual(await fitTools(),[], "All table actions should fit at 800 logical pixels");
  await resize(500,350);
  assert.ok((await box(id("surface-toggle"))).x+25<=500,"Keep the linked chart action visible");
  assert.equal(await win.locator(".scroll").evaluate(el=>el.scrollHeight-el.clientHeight),0,
    "Both CAL1 rows should fit in the short frame");
  await capture("small");
  const math=page.getByRole("button",{name:"Set / Math…"});
  await math.click();
  await page.getByLabel("Math operand").fill("0");
  await page.locator("#table-math").getByTitle("Multiply",{exact:true}).click();
  await id("cell-0-0").filter({hasText:"0.00"}).waitFor();
  await page.keyboard.press("Control+z");
  await id("cell-0-0").filter({hasText:"-16.50"}).waitFor();
  await resize(1280,740);
  assert.deepEqual(await box(win),initial);
  await settings("Compact",11);
  // Compact reduces padding while preserving the 11 pt numeric font.
  assert.equal(await row(),22);
  assert.equal(await id("cell-0-0").evaluate(el=>getComputedStyle(el).fontSize),"15px");
  await settings("Normal",14);
  assert.equal(await row(),37);
  await capture("large");
  await settings("Normal",7,false);
  assert.equal(await row(),37);
  await settings("Normal",11);
  assert.deepEqual(await box(win),initial);
  await id("table-0-1").click();
  await utility.waitFor();
  await afterLayout();
  const small = await box(utility);
  assert.ok(Math.abs(small.width-348)<=3 && Math.abs(small.height-192)<=3);
  // Model the longer choice names found in definitions without changing the demo ROM.
  const choices=await utility.locator(".options").evaluate(group=>{
    const copy=group.cloneNode(true);
    const buttons=[...copy.querySelectorAll("button")];
    buttons.forEach((button,i)=>button.textContent=(i+1)+" Channel O2 Feedback");
    group.after(copy);
    const bounds=()=>buttons.map(button=>{
      const {x,y,width,height}=button.getBoundingClientRect();
      return {x,y,width,height,radius:getComputedStyle(button).borderRadius};
    });
    const layouts=[190,300].map(width=>{
      copy.style.width=width+"px";
      const before=bounds();
      buttons.forEach(button=>button.ariaPressed=String(button.ariaPressed!=="true"));
      return {before,after:bounds()};
    });
    copy.remove();
    return layouts;
  });
  for(const {before,after} of choices){
    assert.deepEqual(after,before,"Changing a switch must not move or resize its choices");
    assert.equal(before[0].width,before[1].width);
    assert.equal(before[0].height,before[1].height);
  }
  const [top,bottom]=choices[0].before;
  assert.ok(bottom.y>=top.y+top.height+3 && top.radius===bottom.radius,"Stacked choices need their own corners and space");
  assert.equal(choices[1].before[0].y,choices[1].before[1].y);
  assert.ok(await utility.getByTestId("flag-word").isHidden());
  await utility.getByText("Raw bytes and bits",{exact:true}).click();
  assert.match(await utility.getByTestId("flag-word").innerText(),/0x02\s+8 bits · Matches disk/);
  await capture("switch");
  await win.getByRole("gridcell").first().dblclick();
  await id("cell-0-0").locator("input").fill("6");
  await page.keyboard.press("Enter");
  await id("cell-0-0").filter({hasText:"6.00"}).waitFor();
  await page.keyboard.press("Control+z");
  await id("cell-0-0").filter({hasText:"-16.50"}).waitFor();
  await utility.getByRole("button",{name:"Off",exact:true}).click();
  await utility.getByRole("button",{name:"Off",exact:true,pressed:true}).waitFor();
  await page.keyboard.press("Control+z");
  await utility.getByRole("button",{name:"On",exact:true,pressed:true}).waitFor();
  await drag(utility.locator(".caption"),55,-85);
  const moved=await box(utility);
  assert.ok(moved.x>=small.x+53 && moved.y<=small.y-83);
  await drag(utility.locator('[data-edge="se"]'),70,35);
  const sized=await box(utility);
  assert.ok(sized.width>=small.width+68 && sized.height>=small.height+33);
  const control = name=>utility.getByRole("button",{name,exact:true}).click();
  await control("Maximize");
  assert.deepEqual(await box(utility),await box(id("window-board")));
  await control("Restore");
  await control("Minimize");
  assert.ok((await box(utility)).height<40);
  await control("Restore");
  await utility.getByRole("button",{name:"On",exact:true}).waitFor();
  assert.deepEqual(await box(utility),sized);
  await resize(1000,700,"106.25%");
  await capture("narrow");
  await resize(540,360,"112.5%");
  await capture("short");
  await resize(1280,740);
  assert.deepEqual(await box(win),initial);
  assert.deepEqual(await box(utility),sized);
  await control("Close");
  await win.getByTestId("cell-0-0").waitFor();
  await page.keyboard.press("Control+F4");
  await win.waitFor({state:"detached"});
  await id("table-0-0").click();
  await id("cell-0-0").waitFor();
  await id("table-2-0").click();
  await id("cell-15-15").waitFor();
  await id("table-2-1").click();
  await id("cell-0-255").dblclick();
  await id("cell-0-255").locator("input").fill("512.50");
  await page.keyboard.press("Enter");
  const shared=id("window-2-0").getByRole("gridcell").last();
  await shared.filter({hasText:"512.50"}).waitFor();
  await page.keyboard.press("Control+z");
  await shared.filter({hasNotText:"512.50"}).waitFor();
  await id("table-2-2").click();
  await afterLayout();
  await capture("multi");
  await resize(1920,1080);
  await capture("wide");
  const scroll=await id("window-2-0").locator(".scroll").evaluate(el=>[el.scrollWidth-el.clientWidth,el.scrollHeight-el.clientHeight]);
  assert.deepEqual(scroll,[0,0],"The 16 × 16 table fits at its natural size on a wide desktop");
  await id("table-2-0").click();
  await afterLayout();
  const tools=id("window-2-0").locator(".verbs");
  assert.ok(await tools.getByRole("button",{name:"Table · Copy Table"}).isVisible());
  for(const [name,icon] of [["Redo","redo"],["Copy Table","copy-table"],["Interpolate","interpolate"],["MAF Scale","maf-scale"]]){
    const image=tools.getByRole("button",{name:"Table · "+name,exact:true}).locator("i");
    assert.ok((await image.evaluate(el=>getComputedStyle(el).maskImage)).includes("/icons/"+icon+".svg"));
  }
  assert.ok(await tools.evaluate(el=>el.scrollWidth===el.clientWidth));
  await tools.getByRole("button",{name:"Table · MAF Scale"}).click();
  const review=page.getByRole("dialog",{name:"Map Studio"});
  await review.getByRole("button",{name:"MAF scaling",pressed:true,exact:true}).waitFor();
  await review.getByRole("button",{name:"Cancel",exact:true}).click();
  await id("table-2-2").click();
  await afterLayout();
  // Closing a different ROM must leave the active editor and its selection intact.
  await id("rom-0").click();
  await page.getByRole("button",{name:"Close file",exact:true}).click();
  await id("window-1-2").getByTestId("cell-0-0").filter({hasText:"-1.73"}).waitFor();
  await page.keyboard.press("Control+Alt+3");
  await afterLayout();
  assert.deepEqual(await box(id("window-1-2")),await box(id("window-board")));
  await page.keyboard.press("Escape");
  await afterLayout();
  assert.ok((await box(id("window-1-2"))).width<600);

  // After the ROM IDs shift, one edit must reach both views in the same render.
  await id("table-1-0").click();
  const folded=id("cell-2-4");
  const curve=id("window-1-1").getByRole("gridcell").nth(36);
  const original=await curve.innerText();
  await folded.dblclick();
  await folded.locator("input").fill("15.00");
  const linked=await folded.evaluate(cell=>{
    const peer=document.querySelector('[data-testid="window-1-1"] tbody tr').querySelectorAll("td")[36];
    return new Promise(resolve=>{
      const observer=new MutationObserver(()=>{
        if(cell.querySelector("input"))return;
        observer.disconnect();
        resolve([cell.textContent.trim(),peer.textContent.trim()]);
      });
      observer.observe(cell,{childList:true,subtree:true});
      cell.querySelector("input").dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",bubbles:true,cancelable:true}));
    });
  });
  assert.deepEqual(linked,["15.00","15.00"]);
  assert.equal(await folded.getAttribute("data-change"),"decrease");
  assert.equal(await curve.getAttribute("data-change"),"decrease");
  await page.keyboard.press("Control+z");
  await curve.filter({hasText:original}).waitFor();
  assert.equal(await curve.getAttribute("data-change"),null);
  assert.equal(await folded.innerText(),original);
  console.log("MDI drag, resize, minimize, maximize, restore, close, inactive switch, selection and shared bytes passed.");
});
