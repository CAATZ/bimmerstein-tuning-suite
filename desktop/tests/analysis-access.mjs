import assert from "node:assert/strict";
import {runPilot, scale} from "./pilot.mjs";

// The logger and the editor use disposable demo data. Stop at the correction preview.
await runPilot(async page => {
  page.setDefaultTimeout(6500);
  const editor = await page.context().newCDPSession(page);
  await editor.send("Emulation.setDeviceMetricsOverride", {
    width:1000, height:700, deviceScaleFactor:scale, mobile:false
  });
  await page.getByTestId("table-2-0").click();
  await page.getByTestId("cell-15-15").waitFor();
  const next = page.context().waitForEvent("page");
  await page.keyboard.press("Control+l");
  const logger = await next;
  logger.setDefaultTimeout(6500);
  const app = logger.getByTestId("logger");
  await app.waitFor();
  const cdp = await logger.context().newCDPSession(logger);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width:1000, height:700, deviceScaleFactor:scale, mobile:false
  });
  const button = name => app.getByRole("button", {name, exact:true});
  const csv = (name, header, rows) => ({
    name, mimeType:"text/csv", buffer:Buffer.from([header, ...rows.map(r => r.join(","))].join("\n"))
  });
  const primary = async (panel, text) => {
    const action = panel.locator("button.primary:enabled:visible");
    assert.deepEqual(await action.allTextContents(), [text]);
    assert.ok((await action.boundingBox()).height >= 28);
  };

  await button("Dyno").click();
  const settings = app.getByRole("group", {name:"Dyno settings", exact:true});
  await primary(settings, "Load log…");
  await app.getByTestId("dyno-csv").setInputFiles(csv("pull.csv",
    "Time (msec),RPM,Throttle,Vehicle Speed",
    Array.from({length:31}, (_, i) => [100*i, 2100+100*i, 100, 55+i])));
  await settings.getByText("pull.csv", {exact:true}).waitFor();
  await primary(settings, "Calculate");
  const details = settings.locator("summary").filter({hasText:"Vehicle and environment"});
  await details.click();
  const numbers = await settings.locator('input[type="number"]:visible').evaluateAll(inputs =>
    inputs.map(el => [el.getBoundingClientRect().height, getComputedStyle(el).fontFamily]));
  assert.ok(numbers.length > 10 && numbers.every(([h, family]) => h >= 28 && family.includes("JetBrains Mono")));
  await details.click();
  await button("Calculate").click();
  await app.getByTestId("dyno-result").getByText(/hp at 5100 rpm/).waitFor();
  assert.equal(await settings.getAttribute("aria-busy"), "false");
  assert.ok(await settings.evaluate(el => el.scrollWidth <= el.clientWidth + 1));

  await button("Diagnostics").click();
  await app.getByTestId("open-csv").setInputFiles(csv("mixture.csv",
    "Time (msec),P18,P12,P8,P11,P2,AFR [P58] (AFR),E2,P21,E19,E13,E218,E23,Target [P60] (AFR)",
    Array.from({length:9}, (_, i) => [i*1000, 1.3+i*0.08, 30, 1800, 20, 90, 14, (i+1)/10, i+2, 0.2+i/10, 0.1, 1, 20, 13.8])));
  await app.getByTestId("value-P18").waitFor();
  await app.getByLabel("Playback speed").selectOption({label:"4×"});
  await button("Play").click();
  await app.getByText("End of file", {exact:true}).waitFor();
  await button("AFR").click();
  await app.getByText("Mean AFR error 0.200").waitFor();
  const ticks = await app.getByRole("img", {name:"Wideband AFR versus target AFR"})
    .locator("text").evaluateAll(nodes => nodes.filter(t => Number.isFinite(Number(t.textContent)))
      .map(t => getComputedStyle(t).fontFamily));
  assert.ok(ticks.length >= 4 && ticks.every(f => f.includes("JetBrains Mono")));
  await button("MAF").click();
  const maf = app.getByRole("region", {name:"MAF analysis"});
  await primary(maf, "Analyze");
  await button("Analyze").click();
  await maf.getByText(/9 accepted/).waitFor();
  await primary(maf, "Review in editor");
  await button("Review in editor").click();
  const dialog = page.getByRole("dialog", {name:"Review correction"});
  await dialog.locator("tbody tr").first().waitFor();
  await primary(dialog, "Apply correction");
  const apply = dialog.getByRole("button", {name:"Apply correction"});
  assert.ok(await apply.evaluate(el => {
    const rect = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(rect.x + rect.width/2, rect.y + rect.height/2));
  }));
  await dialog.getByRole("button", {name:"Cancel"}).click();
  await dialog.waitFor({state:"hidden"});
  assert.equal(await page.locator("td.changed").count(), 0);
});
