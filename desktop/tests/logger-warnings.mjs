import assert from "node:assert/strict";
import { mkdir, mkdtempDisposable, readFile } from "node:fs/promises";
import { join } from "node:path";
import { results, runPilot, selectDemo } from "./pilot.mjs";

await mkdir(results, {recursive:true});
await using dir = await mkdtempDisposable(join(results, "gauge preferences "));
const settings = async () => JSON.parse(await readFile(join(dir.path, "settings.json"), "utf8"));
for (const fresh of [true, false]) {
  await runPilot(async page => {
    const next = page.context().waitForEvent("page", {timeout:10000});
    await page.keyboard.press("Control+l");
    const logger = await next;
    logger.setDefaultTimeout(5000);
    const app = logger.getByTestId("logger");
    const button = name => app.getByRole("button",{name,exact:true});
    const gauge = app.getByTestId("gauge-ECT");
    const title = gauge.getByTitle("Configure gauge");
    const alarm = gauge.getByText(/High · Coolant/);
    const units = app.getByLabel("Units for ECT");
    await selectDemo(app);
    await button("Step").click();
    await button("Instruments").click();
    if (fresh) {
      await logger.keyboard.press("F12");
      await title.click();
      await gauge.getByLabel("Style").selectOption("Trend");
      await title.click();
      await units.selectOption("°F");
      await gauge.getByText(/179\.6 °F/).waitFor();
      await title.click();
      const high = gauge.getByLabel("High",{exact:true});
      await high.fill("176");
      await high.blur();
      await alarm.waitFor();
      await title.click();
      await app.getByRole("region",{name:"Channels"}).locator('input[accept=".xml"]').setInputFiles({
        name:"profile.xml", mimeType:"application/xml",
        buffer:Buffer.from('<profile><parameters><parameter id="ECT" units="°C" dash="selected"/></parameters></profile>')
      });
      await app.getByTestId("gauge-RPM").waitFor({state:"hidden"});
    } else {
      await app.getByTestId("gauge-RPM").locator("svg line").waitFor();
    }
    await gauge.getByText(/82 °C/).waitFor();
    await alarm.waitFor();
    await title.click();
    assert.equal(await gauge.getByLabel("Style").inputValue(),"Trend");
    assert.equal(Number(await gauge.getByLabel("High",{exact:true}).inputValue()),80);
    if (!fresh) {
      await title.click({button:"right"});
      await logger.getByRole("menuitem",{name:"Clear warning"}).click();
      await alarm.waitFor({state:"hidden"});
    }
    const closed = page.waitForEvent("close",{timeout:6000});
    await page.keyboard.press("Control+q").catch(e=>{if(!page.isClosed())throw e;});
    await closed;
  }, ["--demo"], dir.path);
  const {gauge_warnings, gauge_styles} = await settings();
  assert.equal(gauge_styles?.ECT, "Trend");
  assert.equal(gauge_styles?.RPM, "Needle");
  const warning = gauge_warnings?.ECT;
  if (fresh) assert.deepEqual(warning, {below:false,units:"°C",value:80});
  else assert.equal(warning, undefined);
}
console.log("Dashboard styles and warnings survived unit changes, profile selection and restart.");
