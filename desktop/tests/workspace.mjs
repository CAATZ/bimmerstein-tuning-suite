import { checkSurface } from './surface.mjs';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { results, runPilot, scale, showTable, workingSet } from './pilot.mjs';

await runPilot(async (page, dir, pid) => {
  page.setDefaultTimeout(5000);
  // Use the same logical baseline before opening tables. At high device scale
  // the native startup size can put the switch in a collapsed overview tile.
  const cdp = await page.context().newCDPSession(page);
  const viewport = (width,height) => cdp.send('Emulation.setDeviceMetricsOverride', {width,height,deviceScaleFactor:scale,mobile:false});
  await viewport(1280,800);
  const id = name => page.getByTestId(name);
  const key = command => page.keyboard.press(command);
  const open = async (doc, index, name) => {
    await showTable(page, doc, index);
    await page.locator('.frame.active[aria-label*="'+name+'"]').waitFor();
  };
  const edit = async (where, val, save = false) => {
    await id(where).dblclick();
    await id(where).locator('input').fill(val);
    const start = performance.now();
    await key(save ? 'Control+s' : 'Enter');
    await id(where).locator('input').waitFor({ state:'detached' });
    console.log('Edit and refresh including automation, ms', Math.round(performance.now()-start));
  };
  await id('table-2-0').waitFor();
  workingSet(pid);
  const long = await id('rom-2').getAttribute('title');
  const path = join(dir, long);
  const before = await readFile(path);
  await open(0, 1, 'Feature');
  await page.getByRole('button', { name: 'Off', exact: true }).click();
  await key('Control+s');
  await page.getByRole('status').filter({hasText:/Saved.*cal1.bin/}).waitFor();
  assert.equal((await readFile(join(dir, 'cal1.bin')))[0x300], 255);
  await open(2, 2, 'Correction');
  assert.equal(await page.getByRole("group",{name:"Quick adjustments"}).count(),1,"Scalar steps use the table toolbar");
  assert.equal(await page.locator(".frame.active .scalar button").filter({hasText:/^[−+] /}).count(),0);
  await id('cell-0-0').dblclick();
  const scalar=id('cell-0-0').locator('input');
  assert.equal(await scalar.inputValue(),"-1.734");
  await scalar.press('Control+s');
  await scalar.waitFor({state:"detached"});
  assert.deepEqual(await readFile(path), before);
  // The shorter number is an explicit four-count change, even if the
  // definition gives both values the same two-decimal label.
  await edit('cell-0-0', '-1.73', true);
  const precise = Buffer.from(before);
  precise.writeInt16LE(-1730,0x80);
  assert.deepEqual(await readFile(path), precise);
  await edit('cell-0-0','-1.734',true);
  assert.deepEqual(await readFile(path), before);
  await open(2, 0, 'MAF');
  await id('cell-15-15').waitFor();
  assert.equal(await page.locator(".frame.active").getByRole('gridcell').count(), 256);
  await id('x-0').dblclick();
  assert.equal(await id('x-0').locator('input').count(), 0);
  await edit('cell-15-15', '512.50');
  assert.deepEqual(await readFile(path), before);
  await key('Control+z');
  await id('cell-15-15').filter({hasNotText:'512.50'}).waitFor();
  await key('Control+y');
  await id('cell-15-15').filter({hasText:'512.50'}).waitFor();
  await open(2, 1, 'Curve');
  await id('cell-0-255').filter({hasText:'512.50'}).waitFor();
  await id('cell-0-255').click();
  await key('Control+s');
  await page.getByRole('status').filter({hasText:/Saved/}).waitFor();
  const expected = Buffer.from(before);
  expected.writeUInt16LE(8200, 0x400 + 510);
  assert.deepEqual(await readFile(path), expected);
  await key('F5');
  await page.getByRole('status').filter({hasText:/Reopened/}).waitFor();
  await open(2, 0, 'MAF');
  await id('cell-15-15').filter({hasText:'512.50'}).waitFor();
  // Keep the shared-storage exercise, then show the unmodified demo map.
  // The separate corner case verifies the deliberate half-height step in 3D.
  await edit('cell-15-15','1016.00',true);
  await page.getByRole('status').filter({hasText:/Saved/}).waitFor();
  assert.deepEqual(await readFile(path),before);
  await page.getByRole('searchbox').focus();
  await page.getByRole('searchbox').fill('MAF');
  assert.equal(await page.getByRole('navigation').getByRole('button', {name:/Ignition/}).count(),0);
  await key('Escape');
  await page.getByRole('searchbox').fill('');
  await id('cell-0-0').click();
  const size = async (width, height, font) => {
    await viewport(width,height);
    await page.evaluate(font => document.documentElement.style.fontSize = font, font);
    await page.evaluate(() => document.fonts.ready);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth));
    return page.locator(".frame.active").getByRole("grid").boundingBox();
  };
  const initial = await size(1280, 800, '87.5%');
  await page.screenshot({path:join(results,`workspace-${scale}.png`)});
  await size(1000,700,'106.25%');
  await id('cell-15-15').click();
  await page.screenshot({path:join(results,`workspace-narrow-${scale}.png`)});
  await id('cell-0-0').click();
  await size(1280,800,'87.5%');
  await id('cell-0-0').evaluate(el=>el.scrollIntoView({block:'nearest',inline:'nearest'}));
  const restored = await page.locator(".frame.active").getByRole("grid").boundingBox();
  // CDP reports fractional coordinates in floats. Compare actual device pixels.
  for(const dimension of ["width","height"])
    assert.equal(Math.round(initial[dimension]*scale),Math.round(restored[dimension]*scale));
  await key('Control+Alt+3');
  await page.getByRole('navigation').waitFor({state:'hidden'});
  await key('Escape');
  await page.getByRole('navigation').waitFor();
  // Leave the active grid and linked surface in a two-window Tile arrangement.
  while(await page.locator('.tabs div:not(.active)').count())
    await page.locator('.tabs div:not(.active) button:last-child').first().click();
  await size(1680,900,'87.5%');
  await id('surface-toggle').click();
  await page.getByRole('button',{name:'Window menu'}).click();
  await page.getByRole('button',{name:'Tile',exact:true}).click();
  await checkSurface(page);
  workingSet(pid);
  console.log('Workspace, switch, scalar, folded/curve shared data, Undo/Redo, file bytes, filter and layout passed.');
});
