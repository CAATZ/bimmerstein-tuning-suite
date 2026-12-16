import { runPilot } from "./pilot.mjs";
import { checkLogger } from "./logger.mjs";
import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";

await runPilot(async (page,dir)=>{
  page.setDefaultTimeout(6500);
  await page.getByTestId("table-2-0").click();
  await page.getByTestId("cell-15-15").waitFor();
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.getByRole("button",{name:"Logger",exact:true}).click();
  const logger=await next;
  logger.setDefaultTimeout(6500);
  await checkLogger(logger);
  const review=page.getByRole("dialog",{name:"Review correction"});
  await review.waitFor();
  await review.locator("tbody tr").first().waitFor();
  await review.getByRole("button",{name:"Apply correction"}).click();
  await page.getByRole("status").filter({hasText:"Correction applied"}).waitFor();
  assert.ok(await page.locator("td.changed").count()>0);
  await logger.getByRole("button",{name:"Review in editor"}).click();
  await review.getByText(/already applied to this table at revision/).waitFor();
  await review.getByRole("button",{name:"Apply again"}).waitFor();
  await review.getByRole("button",{name:"Cancel"}).click();
  await page.keyboard.press("Control+z");
  await page.getByRole("status").filter({hasText:"Undone"}).waitFor();
  assert.equal(await page.locator("td.changed").count(),0);
  console.log("Paused logger correction recalculated, reviewed, applied and undone.");
  const recording=join(dir,"recordings");
  const list=await readdir(recording);
  for(const ext of [".csv",".svg",".xml",".dyno"]){
    const file=list.find(name=>name.endsWith(ext));
    assert.ok(file);
    const data=await readFile(join(recording,file),"utf8");
    assert.ok(data.length>0);
    if(ext===".svg"){
      const [,w,h]=data.match(/viewBox="0 0 ([.\d]+) ([.\d]+)"/);
      const [,width,height]=data.match(/ width="(\d+)" height="(\d+)"/);
      assert.ok(Math.abs(width*h/w-height)<1,"SVG export must keep the plot aspect ratio");
      assert.match(data,/Engine Speed/);
    }
  }
  // Close the primary window while the logger is still open, as in File > Exit.
  await page.evaluate(()=>window.dispatchEvent(new Event("requestclose"))).catch(e=>{
    if(!String(e).includes("closed")) throw e;
  });
  await page.waitForEvent("close",{timeout:6000}).catch(e=>{if(!page.isClosed()) throw e;});
  console.log("Separate logger, recording, view changes, SVG, profile and playback passed.");
});
