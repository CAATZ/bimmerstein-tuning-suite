import assert from "node:assert/strict";
import {runPilot, scale} from "./pilot.mjs";

await runPilot(async page => {
  page.setDefaultTimeout(5500);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1440, height: 870, deviceScaleFactor: scale, mobile: false
  });
  const draw = () => page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  });
  const id = name => page.getByTestId(name);
  await page.getByRole("button", {name:"Freeform", exact:true}).click();
  await id("table-2-0").click();
  await id("cell-4-3").click();
  await id("surface-toggle").click();
  const frame = id("chart-window");
  const surface = frame.getByTestId("surface");
  const plot = surface.getByTestId("plot");
  const selection = surface.getByTestId("surface-selection");
  const camera = async () => JSON.parse(await plot.getAttribute("data-camera"));
  await surface.locator("[data-rendered=true]").waitFor();
  await draw();
  const original = await plot.boundingBox();
  const height = (await frame.boundingBox()).height;
  const selected = await selection.textContent();
  const before = await camera();

  async function resize(to) {
    const edge = await frame.locator('[data-edge="s"]').boundingBox();
    const x = edge.x + edge.width / 2, y = edge.y + edge.height / 2;
    const delta = to - (await frame.boundingBox()).height;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + delta, {steps:6});
    await page.mouse.up();
    await draw();
  }
  await resize(130);
  assert.ok(await surface.evaluate(el => el.clientHeight < 10 * parseFloat(getComputedStyle(el).fontSize)),
    "Exercise the shortest surface layout");
  const short = await plot.boundingBox();
  const readout = await selection.boundingBox();
  assert.ok(short.height > 0 && readout.height > 0);
  assert.ok(readout.y + readout.height <= short.y + 1 || short.y + short.height <= readout.y + 1,
    "The selected value has its own space outside the plotted area");
  assert.ok(await surface.getByLabel("Slice", {exact:true}).isVisible());
  assert.ok(await plot.evaluate(el => {
    const {left, right, top, bottom} = el.getBoundingClientRect();
    return [left + 6, right - 6].every(x => [top + 6, bottom - 6].every(y =>
      el.contains(document.elementFromPoint(x, y))));
  }), "Every corner belongs to the plot");

  // Use physical hit testing, including the former bottom-right readout region.
  const x = short.x + short.width - 10, y = short.y + short.height - 10;
  await page.mouse.move(x, y);
  await page.mouse.wheel(0, -100);
  await page.waitForFunction(z => JSON.parse(document.querySelector("[data-camera]").dataset.camera).zoom > z, before.zoom);
  await page.mouse.down();
  await page.mouse.move(x - 28, y - 12, {steps:4});
  await page.mouse.up();
  await draw();
  const moved = await camera();
  assert.notEqual(moved.azimuth, before.azimuth);
  assert.ok(await plot.evaluate(el => document.activeElement === el));
  await resize(height);
  const restored = await plot.boundingBox();
  for (const dim of ["width", "height"]) assert.ok(Math.abs(restored[dim] - original[dim]) <= 1);
  assert.deepEqual(await camera(), moved);
  assert.equal(await selection.textContent(), selected);
  assert.equal(await frame.locator(".problem").count(), 0);
  console.log("Short 3D surface retained mouse input, selection and camera through resize.");
});
