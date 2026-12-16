import assert from "node:assert/strict";
import {runPilot} from "./pilot.mjs";

await runPilot(async page=>{
  const next=page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger=await next;
  logger.setDefaultTimeout(5000);
  const app=logger.getByTestId("logger");
  await app.getByTestId("open-csv").setInputFiles({
    name:"labels.csv",mimeType:"text/csv",
    buffer:Buffer.from("Time,P8,Speed [P9] (mph),[P13]\n0,1000,55,10\n")
  });
  await app.getByTestId("value-P8").waitFor();
  const selection=app.getByRole("button",{name:"Channels",exact:true});
  if(await selection.getAttribute("aria-expanded")==="false")await selection.click();
  for(const [id,expected] of [["P8","P8"],["P9","Speed P9"],["P13","P13"]]){
    await app.getByLabel("Filter channels").fill(id);
    const poll=app.getByLabel("Poll "+id,{exact:true});
    await poll.waitFor();
    const labels=await poll.evaluate((input,id)=>{
      const cell=input.closest("tr").cells[1];
      const data=document.querySelector('[data-testid="value-'+id+'"]').closest("tr").cells[0];
      return [cell,data].map(el=>el.innerText.replace("★","").replace("☆","").trim().replace(/\s+/g," "));
    },id);
    assert.deepEqual(labels,[expected,expected]);
  }
});
