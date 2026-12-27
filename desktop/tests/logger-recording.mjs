import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {mkdir, mkdtempDisposable, readFile, readdir, writeFile} from "node:fs/promises";
import {join} from "node:path";
import {results, runPilot, selectDemo} from "./pilot.mjs";

// Complete byte digests from the frozen Qt SwitchTriggeredLogger and CsvLogSession.
const expected = [
  "1fcdea35965b19f915255a5341877dd51a69d7727340cf7f9d834c6ff2f8efc2",
  "0606e00c04d0dd6bbbba19ad40190aeca7f869a8bd4fe0a02aef734d3982bd48",
  "68bfcaf8ba6016c27765bcbc3b3f86d2f115ee122dbbfcde7046382dd6d54551",
];
await mkdir(results,{recursive:true});
await using config = await mkdtempDisposable(join(results,"logger-recording-"));
const logs = join(config.path,"saved logs °C");
const blocked = join(config.path,"occupied");
await writeFile(join(config.path,"settings.json"),JSON.stringify({logger_csv_dir:logs}));
await writeFile(blocked,"unchanged");

async function open(page) {
  const next = page.context().waitForEvent("page",{timeout:10000});
  await page.getByRole("button",{name:"Logger",exact:true}).click();
  const win = await next;
  win.setDefaultTimeout(5000);
  const app = win.getByTestId("logger");
  const button = name => app.getByRole("button",{name,exact:true});
  const csv = text => app.getByTestId("open-csv").setInputFiles({
    name:"generated.csv",mimeType:"text/csv",buffer:Buffer.from(text)
  });
  await button("Recording options").click();
  assert.equal(await button("Set Log Directory…").getAttribute("title"),logs);
  await win.keyboard.press("Escape");
  assert.ok(await button("Recording options").evaluate(el=>document.activeElement===el));
  return {app,button,csv,status:app.getByTestId("recording-status")};
}

async function quit(page,recording=false) {
  const closed = page.waitForEvent("close",{timeout:6000});
  await page.keyboard.press("Control+q").catch(e=>{if(!page.isClosed())throw e;});
  if(recording)await page.getByRole("button",{name:"Stop recording and close",exact:true}).click();
  await closed;
}

await runPilot(async page => {
  const {app,button,csv,status} = await open(page);
  await csv("Time,Ready [S1],Speed (rpm) [E1],Load (%) [E2]\n100,0,850,0\n110,0.5,855,1e-5\n120,,860,\n130,0,,10\n140,1,910,1e16\n");
  await button("Record playback").waitFor();
  if(await button("Channels").getAttribute("aria-expanded")==="false")await button("Channels").click();
  await app.getByLabel("Poll E2",{exact:true}).waitFor();
  await app.getByLabel("Poll S1",{exact:true}).uncheck();
  const start=await button("Record playback").boundingBox();
  await button("Recording options").click();
  await app.getByPlaceholder("Log name").fill("r.2 #1");
  await app.getByLabel("Trigger channel").selectOption("S1");
  const options=app.getByRole("group",{name:"Recording settings"});
  assert.ok(await options.evaluate(el=>{
    const r=el.getBoundingClientRect();
    return r.left>=0 && r.top>=0 && r.right<=innerWidth && r.bottom<=innerHeight && el.scrollWidth<=el.clientWidth+1;
  }));
  await options.press("F1");
  await options.press("Escape");
  await options.waitFor({state:"hidden"});
  assert.deepEqual(await button("Arm Logging").boundingBox(),start);
  await status.getByText(/S1 ≥ 0\.5/).waitFor();
  await app.getByLabel("Poll E1",{exact:true}).uncheck();
  await app.getByLabel("Poll E2",{exact:true}).uncheck();
  assert.equal(await button("Arm Logging").isDisabled(),true);
  await app.getByLabel("Poll E1",{exact:true}).check();
  await app.getByLabel("Poll E2",{exact:true}).check();
  await button("Arm Logging").click();
  await status.getByText(/Armed/).waitFor();
  assert.deepEqual(await button("Stop Logging").boundingBox(),start);
  for (let n=0; n<5; ++n) {
    await button("Step").click();
    await app.getByText((n+1)+" / 5 samples",{exact:true}).waitFor();
  }
  await status.getByText(/Stopped/).waitFor();
  const files = app.getByLabel("Session files");
  assert.equal(await files.locator("option").count(),2);
  assert.ok(await button("Export…").isEnabled());
  assert.ok((await files.inputValue()).startsWith(logs));
  await csv("Time,Speed (rpm) [E1],Load (%) [E2]\n305.5,,\n410,0,-0.0\n550,1,2\n");
  await app.getByText("0 / 3 samples",{exact:true}).waitFor();
  await button("Recording options").click();
  await app.getByPlaceholder("Log name").fill("abs");
  await app.getByLabel("Absolute time").check();
  await button("Recording options").click();
  await button("Record playback").click();
  await status.getByText("Waiting for playback").waitFor();
  await button("Step").click();
  await status.getByText(/Recording · 1 rows?/).waitFor();
  assert.match(await status.innerText(),/Waiting for data/);
  await button("Step").click();
  await status.getByText(/Recording · 2 rows/).waitFor();
  assert.doesNotMatch(await status.innerText(),/Waiting for data/);
  await quit(page,true); // Close an active recorder and compare the final flush after exit.
},["--demo"],config.path);

async function checkFiles() {
  const files = (await readdir(logs)).sort();
  assert.equal(files.length,3);
  const digests = [];
  for (const name of files) {
    assert.match(name,/^ecueditorlog_(abs|r\.2 #1)_\d{8}_\d{6}(_2)?\.csv$/);
    digests.push(createHash("sha256").update(await readFile(join(logs,name))).digest("hex"));
  }
  assert.deepEqual(digests,expected);
}
await checkFiles();
await runPilot(async page => {
  const {app,button,status} = await open(page);
  await selectDemo(app);
  await button("Recording options").click();
  await app.getByLabel("Trigger channel").selectOption("RPM");
  await app.getByLabel("Trigger threshold").fill("");
  await button("Recording options").click();
  await status.getByText(/Enter a trigger threshold/).waitFor();
  assert.ok(await button("Arm Logging").isDisabled());
  await button("End demo").click();
  await selectDemo(app);
  // A blank threshold from the old source must not block the recorder below.
  if(await button("Channels").getAttribute("aria-expanded")==="false")await button("Channels").click();
  const profile = '<profile><logfilelocation dir="'+blocked.replaceAll("&","&amp;")+'"/><parameters><parameter id="RPM" livedata="selected"/></parameters></profile>';
  await app.getByRole("region",{name:"Channels"}).locator('input[accept=".xml"]').setInputFiles({
    name:"bad-dir.xml",mimeType:"application/xml",buffer:Buffer.from(profile)
  });
  await app.locator('input[aria-label="Poll ECT"]:not(:checked)').waitFor();
  await button("Record demo").click();
  const failure=app.locator(".recorder").getByRole("alert").filter({hasText:"occupied"});
  await failure.waitFor();
  await button("Step").click();
  await failure.waitFor();
  await button("Dismiss").click();
  await failure.waitFor({state:"hidden"});
  await status.getByText(/Stopped/).waitFor();
  assert.equal(await readFile(blocked,"utf8"),"unchanged");
  await quit(page);
},["--demo"],config.path);
await checkFiles();
assert.equal(JSON.parse(await readFile(join(config.path,"settings.json"))).logger_csv_dir,logs);
console.log("Three complete Qt recordings matched. Confirmed shutdown flush, restart and profile error handling.");
