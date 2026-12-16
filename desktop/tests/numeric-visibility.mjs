import assert from "node:assert/strict";
import {join} from "node:path";
import {results,runPilot,scale} from "./pilot.mjs";

await runPilot(async page=>{
  page.setDefaultTimeout(5000);
  const cdp=await page.context().newCDPSession(page);
  const resize=async(width,height)=>{
    await cdp.send("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
  };
  const id=name=>page.getByTestId(name);
  const visible=el=>el.evaluate(node=>{
    const b=node.getBoundingClientRect();
    return [b.top+1,b.bottom-1].every(y=>node.contains(document.elementFromPoint(b.x+b.width/2,y)));
  });
  await resize(1000,700);
  await page.keyboard.press("Control+F4");
  await id("window-0-0").waitFor({state:"detached"});
  await id("table-2-0").click();
  await id("cell-15-15").waitFor();
  const map=id("window-2-0").locator(".scroll");
  const overflow=()=>map.evaluate(el=>[el.scrollWidth-el.clientWidth,el.scrollHeight-el.clientHeight]);
  await resize(1000,700);
  await page.screenshot({path:join(results,"folded-fit-"+scale+".png")});
  assert.deepEqual(await overflow(),[0,0],"Fit the 16 × 16 map with both docks open");
  assert.ok(await map.evaluate(el=>parseFloat(getComputedStyle(el.querySelector("table")).fontSize)>=9));
  const freeform=page.getByRole("button",{name:"Freeform",exact:true});
  await freeform.click();
  await resize(1000,700);
  assert.deepEqual(await overflow(),[0,0],"Fit should also use the available width in Freeform");
  await freeform.click();
  await resize(905,675);
  const [horizontal,vertical]=await overflow();
  assert.ok(horizontal>0 && !vertical,"Leave room for the horizontal scrollbar without losing the last row");
  await resize(880,600);
  await map.evaluate(el=>{el.style.scrollSnapType="none";el.scrollLeft=12;el.scrollTop=8;});
  await resize(880,600);
  assert.ok(await map.evaluate(el=>{
    const cut=el.querySelectorAll("td[data-cropped],tr[data-cropped] td");
    return el.querySelector("tr[data-cropped]") && el.querySelector("td[data-cropped]") &&
      [...cut].every(c=>getComputedStyle(c).opacity==="0") &&
      getComputedStyle(el.querySelector("tbody").rows[1].cells[2]).opacity==="1";
  }),"Do not leave colored cells with missing values along either edge");
  await map.evaluate(el=>{el.style.scrollSnapType="";el.scrollTop=el.scrollHeight;el.scrollLeft=el.scrollWidth;});
  await resize(880,600);
  assert.ok(await visible(id("cell-15-15")));
  assert.equal(await id("cell-15-15").evaluate(el=>getComputedStyle(el).opacity),"1");
  await resize(1000,700);
  assert.deepEqual(await overflow(),[0,0]);
  await id("window-2-0").getByRole("button",{name:"Close",exact:true}).click();
  await id("window-2-0").waitFor({state:"detached"});
  await id("table-0-0").click();
  await resize(1280,740);
  await id("cell-0-0").press("Control+a");
  await page.getByRole("button",{name:"Edit menu",exact:true}).click();
  await page.locator(".menubar .panel").getByRole("button",{name:/Edit selection/}).click();
  const dialog=page.getByRole("dialog",{name:"Edit",exact:true});
  await dialog.getByLabel("Operation").selectOption("rampx");
  await dialog.getByLabel("Start").fill("4");
  await dialog.getByLabel("End",{exact:true}).fill("9000");
  await resize(540,360);
  await dialog.getByRole("button",{name:"Preview",exact:true}).click();
  const status=dialog.getByText(/4 changed.*2 limited/);
  await status.waitFor();
  await resize(540,360);
  await page.screenshot({path:join(results,"math-limit-"+scale+".png")});
  assert.ok(await visible(status),"Show limit counts with Apply");
  assert.ok(await visible(dialog.getByRole("button",{name:"Apply",exact:true})));
  assert.ok(await visible(dialog.locator("tbody tr").first()));
  assert.equal(await dialog.locator("tbody td").first().evaluate(el=>getComputedStyle(el).userSelect),"text");
  await dialog.getByLabel("End",{exact:true}).fill("9");
  await status.waitFor({state:"detached"});
  await page.keyboard.press("Escape");
  await resize(1280,740);
  await id("table-2-1").click();
  const area=id("window-2-1").locator(".scroll");
  await id("cell-0-255").focus();
  for(const width of [1280,1440,1600,1920]){
    await resize(width,900);
    // Force a fractional column at the frozen boundary, including during a drag.
    await area.evaluate(el=>{
      el.style.scrollSnapType="none";
      const col=el.querySelector("tbody tr").cells[224];
      el.scrollLeft=col.offsetLeft-el.querySelector("th").offsetWidth+12;
    });
    await resize(width,900);
    const edges=await area.evaluate(el=>{
      const left=el.querySelector("th").getBoundingClientRect().right;
      const right=el.getBoundingClientRect().left+el.clientWidth;
      return [...el.querySelector("table").rows].map(row=>{
        const cells=[...row.cells].slice(1);
        const partial=cells.filter(cell=>{
          const b=cell.getBoundingClientRect();
          return b.left<left-1&&b.right>left+1 || b.left<right-1&&b.right>right+1;
        });
        const hidden=cell=>getComputedStyle(cell).webkitTextFillColor==="rgba(0, 0, 0, 0)";
        return {cut:partial.length,masked:partial.every(hidden),next:!hidden(cells[224])};
      });
    });
    assert.ok(edges.every(e=>e.cut&&e.masked&&e.next),JSON.stringify(edges));
    await area.evaluate(el=>el.scrollLeft=el.scrollWidth);
    await resize(width,900);
    await area.screenshot({path:join(results,"curve-edge-"+width+"-"+scale+".png")});
  }
});
