import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { results, runPilot, scale, showTable } from './pilot.mjs';

async function exercise(page, dir) {
  page.setDefaultTimeout(8000);
  const byId = id => page.getByTestId(id);
  const cell = byId('cell-1-0');
  const capture = name => page.screenshot({ path: join(results, `first-save-${scale}-${name}.png`) });
  const edit = async (target, text) => {
    await target.click();
    await page.keyboard.press('F2');
    await target.locator('input').fill(text);
    await page.keyboard.press('Control+s');
  };

  // Independent expected bytes from tests/parity/CASES.md, including untouched regions.
  const a = Buffer.alloc(0x6000);
  a.set([0x4b, 0x41], 0x10);
  a.set([10, 20, 30, 40], 0x140);
  a.set([50, 60], 0x200);
  a.set([1, 2], 0x210);
  a[0x300] = 2;
  const b = Buffer.from(a);
  b[0x141] = 99;
  async function checkFiles() {
    assert.deepEqual(await readFile(join(dir, 'cal1.bin')), a);
    assert.deepEqual(await readFile(join(dir, 'cal1b.bin')), b);
  }

  await cell.waitFor();
  await checkFiles();
  const metrics = () => page.evaluate(() => ({
    width: innerWidth, height: innerHeight, dpr: devicePixelRatio,
    text: getComputedStyle(document.documentElement).fontSize,
    overflow: document.documentElement.scrollWidth > innerWidth,
  }));
  console.log(await metrics());
  const cdp = await page.context().newCDPSession(page);
  await edit(cell, '6.00');
  await cell.filter({hasText:'6.00'}).waitFor();
  assert.equal(await cell.getAttribute('aria-selected'), 'true');
  assert.ok(await cell.evaluate(el => el === document.activeElement), 'Save lost grid focus');
  const toggle = page.getByRole('button',{name:'Inspector',exact:true});
  if(await toggle.isVisible()){
    await toggle.click();
    await byId('original').filter({hasText:'6.00'}).waitFor();
    await page.keyboard.press('Escape');
    await resize(1000,700,'87.5%');
    await cell.focus();
  }
  await byId('original').filter({ hasText: '6.00' }).waitFor();
  a[0x142] = 40;
  await checkFiles();
  await capture('saved');

  await page.evaluate(() => {
    const data = new DataTransfer();
    data.setData('text/plain', '[Selection3D]\n6.75');
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', {
      clipboardData: data, bubbles: true, cancelable: true,
    }));
  });
  await cell.filter({ hasText: '6.75' }).waitFor();
  await checkFiles();
  await page.keyboard.press('Control+z');
  await cell.filter({ hasText: '6.00' }).waitFor();
  await byId('reopen').click();
  await page.getByRole('status').filter({ hasText: /reopened|reloaded/i }).waitFor();
  await cell.filter({ hasText: '6.00' }).waitFor();
  await checkFiles();

  await byId('rom-1').click();
  assert.equal(await byId('rom-1').getAttribute('aria-pressed'), 'true');
  await edit(byId('cell-0-0'), '34.50');
  await byId('original').filter({ hasText: '34.50' }).waitFor();
  a[0x140] = 78;
  await checkFiles();

  const rpm = byId('x-0');
  await edit(rpm, 'invalid');
  await rpm.locator('input[aria-invalid=true]').waitFor();
  const draft = rpm.locator('input');
  assert.equal(await draft.inputValue(), 'invalid');
  assert.ok(await draft.evaluate(el => el === document.activeElement), 'Invalid draft lost focus');
  await checkFiles();
  await capture('invalid');
  await draft.fill('2240');
  await page.keyboard.press('Control+s');
  await draft.waitFor({ state: 'detached' });
  // Entering the value removes the draft before the asynchronous file write.
  await byId('original').filter({hasText:'2240'}).waitFor();
  a[0x200] = 70;
  await checkFiles();

  await cell.dblclick();
  await cell.locator('input').fill('9.00');
  await page.keyboard.press('Control+Shift+s');
  const dialog = page.getByRole('dialog');
  await dialog.waitFor();
  assert.equal(await cell.locator('input').count(), 0, 'Commit before picking a name');
  await page.keyboard.press('Escape');
  await cell.filter({ hasText: '9.00' }).waitFor();
  await checkFiles();
  await page.keyboard.press('Control+Shift+s');
  await dialog.locator('select').selectOption('cal1b.bin');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await page.getByRole('status').filter({ hasText: /already open/ }).waitFor();
  assert.equal(await cell.innerText(), '9.00');
  await page.keyboard.press('Control+z');
  await cell.filter({ hasText: '6.00' }).waitFor();
  await checkFiles();
  await byId('cell-1-1').click();
  await page.keyboard.press('ArrowLeft');
  assert.equal(await cell.getAttribute('aria-selected'), 'true');
  const tables = page.getByRole('navigation').getByRole('button', { name: 'Ignition' });
  await tables.nth(1).click();
  await byId('cell-0-1').filter({ hasText: '50.25' }).waitFor();
  await cell.click();
  await page.keyboard.type('6.75');
  await page.keyboard.press('Enter');
  await cell.filter({ hasText: '6.75' }).waitFor();
  await showTable(page, 0, 0);
  await cell.filter({ hasText: '6.00' }).waitFor();
  await showTable(page, 1, 0);
  await cell.filter({ hasText: '6.75' }).waitFor();
  await page.keyboard.press('Control+s');
  await page.getByRole('status').filter({ hasText: /Saved.*cal1b.bin/ }).waitFor();
  b[0x142] = 41;
  await checkFiles();
  await showTable(page, 0, 0);
  await cell.filter({ hasText: '6.00' }).waitFor();
  console.log('Passed pending Save, paste, Undo, reopen, ROM targeting, RPM correction and Save As collision.');

  async function resize(width, height, font) {
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width, height, deviceScaleFactor: scale, mobile: false,
    });
    await page.evaluate(async size => {
      document.documentElement.style.fontSize = size;
      await document.fonts.ready;
      // The font probe and then the table's available width use ResizeObserver.
      await new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(done))));
    },font);
    const layout = await metrics();
    console.log(layout);
    assert.equal(layout.overflow, false);
    return page.locator(".frame.active").getByRole("grid").boundingBox();
  }
  const start = await resize(1000, 700, '87.5%');
  await capture('wide');
  await resize(540, 360, '112.5%');
  await byId('cell-1-1').scrollIntoViewIfNeeded();
  await capture('short');
  assert.deepEqual(await resize(1000, 700, '87.5%'), start);
  console.log('Restored grid bounds', start);

  await page.keyboard.press('Control+Shift+s');
  await dialog.locator('select').selectOption('copy.bin');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await page.getByRole('status').filter({ hasText: /Saved.*copy.bin/ }).waitFor();
  assert.deepEqual(await readFile(join(dir, 'copy.bin')), a);
  await page.reload();
  await byId('rom-0').filter({ hasText: 'copy.bin' }).waitFor();
  await cell.filter({ hasText: '6.00' }).waitFor();
  await checkFiles();
  console.log('Save As survived WebView reload.');

  // Deliver both commands in one task, before native IPC can return the new revision.
  await cell.dblclick();
  await cell.locator('input').fill('7.50');
  await page.evaluate(() => {
    const press = (key, ctrlKey = false) => document.activeElement.dispatchEvent(
      new KeyboardEvent('keydown', { key, ctrlKey, bubbles: true, cancelable: true }));
    press('Enter');
    press('s', true);
  });
  await byId('original').filter({ hasText: '7.50' }).waitFor();
  const copy = Buffer.from(a);
  copy[0x142] = 42;
  assert.deepEqual(await readFile(join(dir, 'copy.bin')), copy);
  await checkFiles();
  console.log('Immediate Save used the applied revision.');

  // Send the next edit while the first is still awaiting its native reply.
  const saved = page.getByRole('status').filter({hasText:'Saved'});
  const first = byId('cell-0-0');
  await first.click();
  await page.keyboard.press('3');
  await first.locator('input').evaluate(input => {
    for (const key of ['Tab','7','5','Home','.','ArrowLeft','6','Enter','ArrowDown','9','Enter','s']) {
      input.dispatchEvent(new KeyboardEvent('keydown',{key,ctrlKey:['s','ArrowDown'].includes(key),bubbles:true,cancelable:true}));
    }
  });
  // The intermediate cell's baseline is -9.00. A substring match can resolve
  // against that cell while the previous Save status is still on screen.
  await byId('original').filter({hasText:/^9\.00$/}).waitFor();
  await saved.waitFor();
  assert.equal(await byId('cell-0-1').innerText(),'6.75');
  copy.set([36,41,42,44],0x140);
  assert.deepEqual(await readFile(join(dir,'copy.bin')),copy);
  await checkFiles();
  console.log('Consecutive Tab, Enter, arrow and Save used three ordered edits.');
}


await runPilot(exercise);
