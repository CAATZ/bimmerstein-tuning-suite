// Simulate the device only. Acquisition, recording and the editor are the release app.
import assert from "node:assert/strict";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, scale } from "./pilot.mjs";

function frame(payload) {
  const bytes=[0x12,payload.length+3,...payload];
  return Buffer.from([...bytes,bytes.reduce((a,b)=>a^b)]).toString("hex");
}
const channels = [
  ["P8","rpm","x*100"],["P9","mph"],["P13","%"],["P18","V","x*0.008+1.3"],
  ["P12","g/s"],["P11","°C"],["P2","°C"],["P58","AFR","x*0.1"],["P60","AFR","x*0.1"],
  ["E2","load","x*0.1"],["P21","ms"],["E19","%","x*0.1"],["E13","%","x*0.1"],
  ["E218","bool"],["E23","%"],["SEQ","index"],["S1","bool"]
];
const defs=channels.map(([id,units,expr="x"],i)=>
  `<ecuparam id="${id}" name="${id}"><ecu id="DEMO001"><address>${(0xf000+i).toString(16)}</address></ecu><conversions><conversion units="${units}" expr="${expr}"/></conversions></ecuparam>`
).join("");
const xml=`<logger><protocol id="DS2">${defs}<ecuparam id="OLD"><ecu id="OTHER"><address>F099</address></ecu></ecuparam></protocol></logger>`;
const replies=Array.from({length:150},(_,i)=>
  frame([160,21+Math.min(i,30),55+i,100,i,30,20,90,140,138,i+1,i+2,i+2,1,1,20,i,0]));
const script=JSON.stringify({
  [frame([0])]:frame([160,...Buffer.from("DEMO001")]),
  [frame([6,channels.length,240,0])]:replies
});

await runPilot(async (page,dir)=>{
  page.setDefaultTimeout(8000);
  await page.getByTestId("table-2-0").click();
  await page.getByTestId("cell-15-15").waitFor();
  const next=page.context().waitForEvent("page",{timeout:10000});
  await page.getByRole("button",{name:"Logger",exact:true}).click();
  const logger=await next;
  logger.setDefaultTimeout(8000);
  const app=logger.getByTestId("logger");
  const click=name=>app.getByRole("button",{name,exact:true}).click();
  const shot=name=>logger.screenshot({path:join(results,`live-${scale}-${name}.png`)});
  await app.waitFor();
  await logger.evaluate(()=>{
    window.trace=new BroadcastChannel("logger-overlay");
    window.trace.onmessage=event=>window.overlay=event.data;
  });
  await click("Connect…");
  const dialog=app.getByRole("dialog",{name:"Connect to DS2 logger"});
  await dialog.getByLabel("Adapter").selectOption("simulation");
  await dialog.getByRole("button",{name:"Scan"}).click();
  assert.equal(await dialog.getByLabel("Port",{exact:true}).inputValue(),"SIM");
  await dialog.getByLabel("Logger XML").setInputFiles({name:"logger.xml",mimeType:"application/xml",buffer:Buffer.from(xml)});
  await dialog.getByLabel("Replies JSON").setInputFiles({name:"replies.json",mimeType:"application/json",buffer:Buffer.from(script)});
  await shot("setup");
  assert.equal(await dialog.getByLabel("Adapter").inputValue(),"simulation");
  await click("Connect");
  await app.getByText(/DS2 simulation.*DEMO001/).waitFor();
  await app.getByTestId("value-S1").getByText("0",{exact:true}).waitFor();
  const dock=app.getByRole("button",{name:"Channels",exact:true});
  const collapsed=(await dock.getAttribute("aria-expanded"))==="false";
  if(collapsed)await dock.click();
  assert.ok(await app.getByLabel("Poll OLD").isDisabled());
  if(collapsed)await dock.click();
  await logger.waitForFunction(()=>window.overlay?.P8?.rpm>0);
  assert.equal(await logger.evaluate(()=>window.overlay.P2["°F"]),194);
  assert.ok(await app.getByRole("button",{name:"Play",exact:true}).isHidden());
  await click("Record simulation");
  await app.getByTestId("recording-status").getByText(/Recording/).waitFor();
  await click("Instruments");
  await app.getByTestId("gauge-P8").waitFor();
  await shot("dashboard");
  await click("Review");
  await app.getByTestId("logger-plot").locator("path").first().waitFor({state:"attached"});
  await click("Pause graph");
  const frozen=await app.getByLabel("Graph sample").getAttribute("max");
  // One stalled renderer and an independent document edit during capture.
  const stall=logger.evaluate(()=>{
    const until=performance.now()+750;
    while (performance.now()<until) { /* intentionally busy for this test */ }
  });
  await page.getByTestId("cell-0-0").click();
  await page.keyboard.press("PageUp");
  await page.locator("td.changed").first().waitFor();
  await page.keyboard.press("Control+z");
  await stall;
  assert.equal(await app.getByLabel("Graph sample").getAttribute("max"),frozen);
  await click("Resume graph");
  await click("AFR");
  await app.getByText("Mean AFR error 0.200").waitFor();
  await app.getByTestId("recording-status").getByText(/Recording · (?:[2-9]\d|1\d\d) rows/).waitFor();
  await click("Pause");
  await app.getByTestId("recording-status").getByText("Polling paused").waitFor();
  await app.getByRole("button",{name:"Resume",exact:true}).waitFor();
  await click("Stop Logging");
  await app.getByTestId("recording-status").getByText(/Stopped ·/).waitFor();
  const status=await app.getByTestId("recording-status").innerText();
  const count=Number(status.match(/Stopped · (\d+) rows/)[1]);
  const file=(await readdir(join(dir,"recordings"))).find(n=>n.endsWith(".csv"));
  assert.match(file,/^ecueditorlog_simulation_/);
  const csv=await readFile(join(dir,"recordings",file),"utf8");
  const [, ...lines]=csv.trim().split(/\r?\n/);
  assert.equal(lines.length,count);
  const data=lines.map(line=>line.split(",").map(Number));
  const first=data[0].at(-2);
  data.forEach((row,i)=>{
    assert.equal(row[0],100*i);
    assert.equal(row.at(-2),first+i);
    assert.equal(row[1],(21+Math.min(first+i,30))*100);
    assert.equal(row.at(-1),0);
  });
  await writeFile(join(results,`live-${scale}-recording.json`),JSON.stringify({xml,script,csv,first,count}));
  console.log("DS2 simulation", {count,first,last:data.at(-1).at(-2),lost:0,duplicates:0,reordered:0});
  await logger.waitForFunction(()=>!Object.keys(window.overlay).length);
  await click("Dyno");
  await click("Use recent samples");
  await click("Calculate");
  await app.getByTestId("dyno-result").getByText(/hp at/).waitFor();
  await click("Elapsed time");
  await click("Calculate");
  await app.getByText("0.50 s").first().waitFor();
  await click("Injector");
  await click("Analyze");
  await app.getByText(/1.000 ms/).first().waitFor();
  await click("MAF");
  await click("Analyze");
  await click("Review in editor");
  const review=page.getByRole("dialog",{name:"Review correction"});
  await review.locator("tbody tr").first().waitFor();
  await review.getByRole("button",{name:"Apply correction"}).click();
  await page.getByRole("status").filter({hasText:"Correction applied"}).waitFor();
  await page.keyboard.press("Control+z");
  await click("Diagnostics");
  await click("Resume");
  await logger.waitForFunction(()=>window.overlay?.P8?.rpm>0);
  await click("Disconnect");
  await app.getByTestId("value-P8").getByText("Stale").waitFor();
  await click("Reconnect");
  await logger.waitForFunction(()=>window.overlay?.SEQ?.index<10);
  await shot("reconnected");
  await logger.evaluate(()=>window.trace.close());
  await page.evaluate(()=>window.dispatchEvent(new Event("requestclose"))).catch(e=>{
    if (!String(e).includes("closed")) throw e;
  });
  await page.waitForEvent("close",{timeout:6000}).catch(e=>{if(!page.isClosed()) throw e;});
});
