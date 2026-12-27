import assert from 'node:assert/strict';
import { mkdtempDisposable, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { results, runPilot, scale } from './pilot.mjs';

async function expectEmpty(page) {
  page.setDefaultTimeout(8000);
  await page.getByRole('button', { name: 'File menu' }).waitFor();
  assert.equal(await page.getByTestId(/^rom-\d+$/).count(), 0);
  assert.equal(await page.getByRole('grid').count(), 0);
}

await runPilot(expectEmpty, []);

// The ordinary open path must work independently of --demo and private examples.
await using dir = await mkdtempDisposable(join(results, 'imported CAL1 '));
const definition = join(dir.path, 'cal.xml');
const image = join(dir.path, 'Imported CAL1.bin');
const xml = `<rom>
  <romid><xmlid>CAL1</xmlid><internalidaddress>10</internalidaddress>
    <internalidstring>0x4B41</internalidstring><filesize>24kb</filesize></romid>
  <table name="Ignition" category="Spark" type="3D" sizex="2" sizey="2" storageaddress="140">
    <description>Ignition timing by load and engine speed</description>
    <scaling expression="x*0.75-24" units="deg" format="0.00" fineincrement="0.25" coarseincrement="3"/>
    <table type="X Axis" name="RPM" storageaddress="200"><scaling expression="x*32" format="0"/></table>
    <table type="Y Axis" name="Load" storageaddress="210"><scaling expression="x" format="0"/></table>
  </table>
  <table name="No description" category="Spark" type="2D" sizex="2" storageaddress="160">
    <scaling expression="x" format="0"/>
    <table type="X Axis" name="RPM" storageaddress="200"><scaling expression="x*32" format="0"/></table>
  </table>
</rom>`;
const expected = Buffer.alloc(0x6000);
expected.set([0x4b, 0x41], 0x10);
expected.set([10, 20, 30, 40], 0x140);
expected.set([50, 60], 0x200);
expected.set([1, 2], 0x210);
expected[0x300] = 2;
await writeFile(definition, xml);
await writeFile(image, expected);

await runPilot(async page => {
  page.setDefaultTimeout(8000);
  const button = name => page.getByRole('button', { name, exact: true });
  const rom = page.getByTestId('rom-0');
  const dirty = rom.getByTitle('Unsaved changes');
  await rom.filter({ hasText: 'Imported CAL1.bin' }).waitFor();
  assert.equal(await page.getByTestId(/^rom-\d+$/).count(), 1);
  assert.equal(await page.getByRole('grid').count(), 0);
  const search = page.getByRole('searchbox');
  await search.fill("No description");
  const plain=page.locator("nav .entry:enabled").filter({hasText:"No description"});
  await plain.click();
  await page.getByRole("grid").waitFor();
  await plain.and(page.locator(":focus")).waitFor();
  await page.keyboard.press("Control+F4");
  await page.getByRole("grid").waitFor({state:"detached"});
  await search.fill('Ignition');
  await page.locator('nav .entry:enabled').filter({hasText:'Ignition'}).waitFor();
  await search.press('Enter');
  const cell = page.getByTestId('cell-1-0');
  await cell.filter({ hasText: '-1.50' }).waitFor();
  await page.locator('.frame.active .summary:focus').waitFor();
  assert.equal(await page.locator('td[aria-selected=true]').count(),0);
  assert.equal(await page.getByTestId("original").textContent(),"—");
  assert.equal(await page.getByTestId("cell-0-0").evaluate(el=>getComputedStyle(el).boxShadow),"none");
  await page.keyboard.press("3");
  assert.equal(await page.locator("td input").count(),0);
  const clipped = await page.getByRole('gridcell').evaluateAll(async cells => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const range = document.createRange();
    return cells.filter(el => {
      range.selectNodeContents(el);
      const text = range.getBoundingClientRect();
      const box = el.getBoundingClientRect();
      return text.left < box.left || text.right > box.right;
    }).map(el => el.textContent.trim());
  });
  await page.screenshot({ path: join(results, `imported-${scale}.png`) });
  assert.deepEqual(clipped, [], 'Grid values must fit inside their cells');

  await cell.dblclick();
  await cell.locator('input').fill('6.00');
  await button('Save').click();
  // The draft reaches the grid before the separate disk write completes.
  await page.getByRole('status').filter({hasText:'Saved · Imported CAL1.bin'}).waitFor();
  await cell.filter({ hasText: '6.00' }).waitFor();
  assert.equal(await dirty.count(), 0);
  expected[0x142] = 40;
  assert.deepEqual(await readFile(image), expected);

  // Python's table shortcuts reuse the toolbar step and math operand.
  await cell.press('+');
  await cell.filter({hasText:'9.00'}).waitFor();
  await cell.press('_');
  await cell.filter({hasText:'6.00'}).waitFor();
  const operand=page.getByLabel('Math operand');
  const compact=!await operand.isVisible();
  if(compact)await page.getByRole('button',{name:'Set / Math…'}).click();
  await operand.fill('2');
  if(compact)await page.keyboard.press('Escape');
  await cell.press('*');
  await cell.filter({hasText:'12.00'}).waitFor();
  await page.keyboard.press('Control+z');
  await cell.filter({hasText:'6.00'}).waitFor();

  // A fine edit smaller than the stored resolution still moves one raw count.
  const steps=page.getByRole("group",{name:"Quick adjustments"});
  assert.deepEqual(await steps.getByRole("button").evaluateAll(items=>items.map(el=>el.ariaLabel)),
    ["Fine −","Fine +","Coarse −","Coarse +"]);
  assert.match(await button("Fine +").getAttribute("title"),/0\.25 deg.*0\.75 deg/s);
  await button('Coarse +').click();
  await cell.filter({ hasText: '9.00' }).waitFor();
  await cell.press('PageDown');
  await cell.filter({ hasText: '8.25' }).waitFor();
  await page.keyboard.press('F5');
  await button('Keep editing').click();
  assert.equal(await cell.innerText(), '8.25');
  await dirty.waitFor();
  assert.deepEqual(await readFile(image), expected);

  // Discard must reread the file, including changes made outside the editor.
  expected[0x143] = 42;
  await writeFile(image, expected);
  await page.getByTestId('reopen').click();
  await button('Discard and reload').click();
  await page.getByRole('status').filter({hasText:'Reopened'}).waitFor();
  assert.equal(await page.getByRole('grid').count(),1,"Reload restores the table and external changes");
  await cell.filter({ hasText: '6.00' }).waitFor();
  await page.getByTestId('cell-1-1').filter({ hasText: '7.50' }).waitFor();
  assert.equal(await dirty.count(), 0);
  await button('File menu').click();
  await page.getByRole('button',{name:/^Close ROM\s*Ctrl\+W$/}).click();
  await rom.waitFor({ state: 'detached' });
  await expectEmpty(page);
}, ['--def', definition, '--open', image]);

assert.deepEqual(await readFile(image), expected);
assert.equal(await readFile(definition, 'utf8'), xml);
console.log('Blank launch, imported CAL1, Save in place, canceled and discarded reload, and final close passed.');
