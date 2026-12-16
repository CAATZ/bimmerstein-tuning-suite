import assert from "node:assert/strict";
import {mkdir,mkdtempDisposable,readFile,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await mkdir(results,{recursive:true});
await using temp=await mkdtempDisposable(join(results,"help and shortcuts "));
for (const font_size of [11,14]) {
  await writeFile(join(temp.path,"settings.json"),JSON.stringify({
    editor:{fontSize:font_size,appearance:font_size===14?"Light":"Dark"},window:[1000,700],
  }));
  await runPilot(async (page,dir)=>{
    page.setDefaultTimeout(5500);
    const id=name=>page.getByTestId(name);
    const key=key=>page.keyboard.press(key);
    const cdp=await page.context().newCDPSession(page);
    const resize=async(width,height)=>{
      await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
      await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
      assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    };
    await resize(1000,700);
    const initial=await id("cell-1-1").boundingBox();
    const original=await readFile(join(dir,"cal1.bin"));
    await key("F1");
    const shortcuts=page.getByRole("dialog",{name:"Keyboard Shortcuts"});
    await shortcuts.getByText(/Shift\+I/).waitFor();
    await key("Escape");
    for(const label of ["User Manual","About BimmerStein Tuning Suite"]){
      await page.getByRole("button",{name:"Help menu"}).click();
      await page.locator(".menubar .panel").getByRole("button",{name:label}).click();
      const panel=page.getByRole("dialog",{name:label.split(" Bimmer")[0]});
      if(label==="User Manual")await panel.getByRole("heading",{name:"Save and recover"}).waitFor();
      else {
        await panel.getByText("0.2.0 Beta 1 · Rust Preview",{exact:true}).waitFor();
        await panel.getByText(/GPL-3\.0-or-later/).waitFor();
        await page.screenshot({path:join(results,"about-"+scale+"-"+font_size+".png")});
      }
      for (const size of [[540,360],[460,320],[1000,700]]) {
        await resize(...size);
        const close=panel.getByRole("button",{name:"Close"});
        assert.ok(await close.evaluate(el=>{
          const b=el.getBoundingClientRect();
          return document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)===el;
        }));
      }
      await key("Escape");
    }
    assert.deepEqual(await id("cell-1-1").boundingBox(),initial);
    const cell=id("cell-0-0");
    await cell.dblclick();
    const input=cell.locator("input");
    await input.fill("-12");
    await input.evaluate(el=>{
      for(const key of ["Enter","s","w","F5"])el.dispatchEvent(new KeyboardEvent("keydown",
        {key,ctrlKey:key==="s"||key==="w",bubbles:true,cancelable:true,isComposing:true}));
    });
    assert.equal(await input.inputValue(),"-12");
    assert.equal(await page.locator("dialog[open]").count(),0);
    await key("Escape");
    await key("Control+Alt+3");
    await page.locator(".badge.layout").filter({hasText:"Focus"}).waitFor();
    await key("Control+Alt+1");
    await page.locator(".badge.layout").filter({hasText:"Freeform"}).waitFor();
    await page.evaluate(()=>{
      const original=HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext=function(kind,...args){
        return kind.startsWith("webgl") ? null : original.call(this,kind,...args);
      };
    });
    await id("surface-toggle").click();
    const chart=id("chart-window");
    await chart.getByRole("alert").filter({hasText:"still use the grid"}).waitFor();
    await chart.getByRole("button",{name:"Close",exact:true}).click();
    await cell.press("PageUp");
    await cell.filter({hasText:"-15.75"}).waitFor();
    await key("Control+w");
    await page.getByRole("dialog",{name:"Close ROM"}).getByText("Keep editing").click();
    await key("Control+z");
    await cell.filter({hasText:"-16.50"}).waitFor();
    assert.deepEqual(await readFile(join(dir,"cal1.bin")),original);
    await id("table-2-0").click();
    await id("cell-1-1").click();
    await key("Control+a");
    await key("Shift+i");
    await page.getByRole("status").filter({hasText:/Applied/}).waitFor();
    await key("Control+w");
    await page.getByRole("dialog",{name:"Close ROM"}).getByText("Discard and close ROM").click();
    await id("table-2-0").waitFor({state:"detached"});
    console.log("Help, keyboard, simulated composition, WebGL fallback and compact restore",scale,font_size);
  },["--demo"],temp.path);
}
