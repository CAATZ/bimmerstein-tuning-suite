import assert from 'node:assert/strict';
import { join } from 'node:path';
import { results, scale } from './pilot.mjs';

// Invoked by the workspace case with the synthetic folded MAF grid and surface visible.
export async function checkSurface(page) {
  const surface = page.getByTestId('surface');
  const plot = surface.getByTestId('plot');
  const marker = surface.getByTestId('marker');
  const readout = surface.getByTestId('surface-selection');
  const camera = async () => JSON.parse(await plot.getAttribute('data-camera'));
  const toggle = name => surface.getByRole('button', { name, exact: true }).click();
  const afterDraw = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  const capture = name => surface.screenshot({ path: join(results, `surface-${scale}-${name}.png`) });

  await page.locator('[data-testid=plot][data-rendered=true]').waitFor();
  const cell = page.getByTestId('cell-4-3');
  await cell.click();
  await marker.waitFor();
  await afterDraw();
  const original = (await cell.innerText()).trim();
  const selected = await readout.innerText();
  assert.ok(selected.includes(original));
  const start = await camera();
  assert.deepEqual(start, { azimuth: 131.3, elevation: 32.9, zoom: 1, dx: 0, dy: 0, orthographic:false });
  await capture('connected');

  await toggle('View options');
  await afterDraw();
  const dot = () => marker.evaluate(el => el.style.transform);
  const initial = await dot();
  await toggle('Flip X');
  await afterDraw();
  assert.notEqual(await dot(), initial);
  await toggle('Flip Y');
  await afterDraw();
  assert.notEqual(await dot(), initial);
  assert.equal(await readout.innerText(), selected);
  await page.keyboard.press('Escape');

  await plot.scrollIntoViewIfNeeded();
  const bounds = await plot.boundingBox();
  const cx = bounds.x + bounds.width / 2, cy = bounds.y + bounds.height / 2;
  async function drag(button, x, y) {
    await page.mouse.move(cx, cy);
    await page.mouse.down({ button });
    await page.mouse.move(cx + x, cy + y, { steps: 8 });
    await page.mouse.up({ button });
    await afterDraw();
  }
  const before = performance.now();
  await drag('left', 35, 18);
  const rotated = await camera();
  assert.notEqual(rotated.azimuth, start.azimuth);
  assert.notEqual(rotated.elevation, start.elevation);
  console.log('Orbit, 8 mouse moves and two frames including automation, ms', Math.round(performance.now() - before));
  await drag('middle', 12, 7);
  const panned = await camera();
  assert.equal(panned.azimuth, rotated.azimuth);
  assert.ok(panned.dx > 0 && panned.dy > 0);
  await page.mouse.wheel(0, -100);
  await page.waitForFunction(() => JSON.parse(document.querySelector('[data-camera]').dataset.camera).zoom > 1);
  const zoomed = await camera();
  await toggle('View options');
  await toggle('Stepped');
  await page.keyboard.press('Escape');
  await afterDraw();
  assert.deepEqual(await camera(), zoomed);
  assert.equal(await readout.innerText(), selected);
  await capture('stepped');
  await cell.dblclick();
  await cell.locator('input').fill('128.00');
  await page.keyboard.press('Enter');
  await readout.filter({ hasText: '128.00' }).waitFor();
  await afterDraw();
  assert.deepEqual(await camera(), zoomed);
  await page.keyboard.press('Control+z');
  await cell.filter({ hasText: original }).waitFor();
  await toggle('Reset view');
  assert.deepEqual(await camera(), start);
  await toggle('View options');
  assert.equal(await surface.getByRole('button', { name: 'Stepped' }).getAttribute('aria-pressed'), 'true');
  for (const name of ['Stepped', 'Flip Y', 'Flip X']) await toggle(name);
  await page.keyboard.press('Escape');
  await afterDraw();
  assert.equal(await dot(), initial);
  assert.equal(await readout.innerText(), selected);
  console.log('Surface camera, pan, zoom, flips, Stepped, edit and linked selection passed.');
}
