import assert from 'node:assert/strict';
import { mkdir, mkdtempDisposable, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { results, runPilot, scale } from './pilot.mjs';

// The desktop transposes physical Y curves. Both charts must show identical data.
await mkdir(results,{recursive:true});
await using dir = await mkdtempDisposable(join(results, 'linked charts '));
const definition = join(dir.path, 'linked.xml');
const image = join(dir.path, 'linked.bin');
const axis = (role, name, storage, units) => `<table type="${role} Axis" name="${name}" storageaddress="${storage}">
  <scaling expression="x" units="${units}" format="0"/></table>`;
const rpm = role => axis(role,'Engine Speed','200','RPM');
const xml = `<rom>
  <romid><xmlid>CAL1</xmlid><internalidaddress>10</internalidaddress>
    <internalidstring>0x4B41</internalidstring><filesize>24kb</filesize></romid>
  ${['Y','X'].map(role => `<table name="Curve ${role}" type="2D" size${role.toLowerCase()}="4" storageaddress="140">
    <scaling expression="x-30" units="deg" format="0.00"/>${rpm(role)}</table>`).join('')}
  <table name="Test Map" type="3D" sizex="4" sizey="3" storageaddress="140">
    <scaling expression="x-30" units="deg" format="0.00"/>
    ${rpm('X')}${axis('Y','Load','210','mg/stroke')}
  </table>
  <table name="Z Other" type="2D" sizex="4" storageaddress="180">
    <scaling expression="x" units="deg" format="0"/>${rpm('X')}
  </table>
  <table name="ZZ precision" type="3D" sizex="4" sizey="3" storageaddress="140">
    <scaling expression="x*0.021" units="g/s" format="0.0"/>
    ${rpm('X')}${axis('Y','Load','210','mg/stroke')}
  </table>
</rom>`;
const expected = Buffer.alloc(0x6000);
expected.set([0x4b, 0x41], 0x10);
expected.set([10, 20, 30, 40, 20, 10, 30, 40, 25, 30, 40, 50], 0x140);
expected.set([10, 20, 70, 90], 0x200);
expected.set([1, 2, 4], 0x210);
await writeFile(definition, xml);
await writeFile(image, expected);

await runPilot(async page => {
  page.setDefaultTimeout(5500);
  const id = key => page.getByTestId(key);
  const chart = id('chart-window');
  const close = () => chart.getByRole('button', {name:'Close',exact:true}).click();
  const draw = () => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  const cdp = await page.context().newCDPSession(page);
  const size = async (width,height,fontSize) => {
    await cdp.send('Emulation.setDeviceMetricsOverride', {width,height,deviceScaleFactor:scale,mobile:false});
    await page.evaluate(fontSize => document.documentElement.style.fontSize = fontSize, fontSize);
    await page.evaluate(() => document.fonts.ready);
    await draw();
  };
  const capture = name => chart.screenshot({path:join(results,`linked-${name}-${scale}.png`)});
  await size(1360,800,'87.5%');
  await page.getByRole("button",{name:"Regular expression"}).click();
  await page.getByRole('searchbox').fill('Curve|Map');
  for (const i of [0,1]) {
    await id('table-0-'+i).click();
    await id('window-0-'+i).getByTestId('cell-0-3').click();
    await id('window-0-'+i).getByRole('button',{name:'Curve',exact:true}).click();
    await chart.locator('svg').waitFor();
    await capture('curve-'+i);
    const body = await chart.locator('.body').boundingBox();
    const graph = await chart.locator('svg').boundingBox();
    assert.ok(body.height-graph.height < 85, 'Curve uses the available chart window');
    const marker = await chart.locator('circle').boundingBox();
    assert.ok(Math.abs(marker.width-marker.height)<1, 'Curve marker stays round');
    assert.match(await chart.innerText(),/10\.00 deg/);
    assert.match(await chart.innerText(),/90 RPM/);
    const trace = chart.locator('polyline');
    assert.equal(await trace.evaluate(el=>el.points.length),4);
    // The second point is one eighth of the axis span, not one third.
    const point = await trace.evaluate(el => {
      const p = el.points;
      const fraction = (p[1].x-p[0].x)/(p[3].x-p[0].x);
      const {x,y} = p[1].matrixTransform(el.getScreenCTM());
      return {x,y,fraction};
    });
    assert.ok(Math.abs(point.fraction-0.125)<1e-4);
    await page.mouse.click(point.x,point.y);
    assert.equal(await id('cell-0-1').getAttribute('aria-selected'),'true');
    await close();
  }

  await id('table-0-2').click();
  await id('cell-2-3').click();
  const openSurface = async () => {
    await id('surface-toggle').click();
    await chart.locator('[data-rendered="true"]').waitFor();
    await draw();
  };
  await openSurface();
  const plot = id('plot');
  const original = await plot.boundingBox();
  const area=await chart.locator('.body').boundingBox();
  assert.ok(original.height>area.height*.63,"The map should use most of its window before opening View options");
  assert.ok(await chart.getByLabel("Projection").isHidden());
  await capture('surface');
  const ramp = () => chart.locator('.scale div').evaluate(el=>getComputedStyle(el).backgroundImage);
  const before = await ramp();
  const setPalette = async label => {
    await page.getByRole('button',{name:'Settings',exact:true}).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('Heatmap').selectOption({label});
    await dialog.getByRole('button',{name:'OK',exact:true}).click();
    await draw();
  };
  await setPalette('Viridis (perceptual)');
  assert.notEqual(await ramp(),before);
  await capture('viridis');
  await setPalette('Classic Rainbow');
  assert.equal(await ramp(),before);
  await size(760,445,'112.5%');
  await capture('short');
  const overflow = () => chart.locator('.body').evaluate(e=>[e.scrollWidth-e.clientWidth,e.scrollHeight-e.clientHeight]);
  assert.deepEqual(await overflow(),[0,0]);
  assert.ok((await plot.boundingBox()).height>=54);
  assert.match(await id('surface-selection').innerText(), /20\.00 deg/);
  const options=chart.getByRole('button',{name:'View options',exact:true});
  const cameraView=chart.getByLabel('Camera view');
  assert.ok(await cameraView.isHidden(),"Keep secondary tools behind View options in the smallest tile");
  for(const strip of [chart.locator('.tools'),id('surface-selection')]){
    assert.ok(await strip.evaluate(el=>el.scrollWidth<=el.clientWidth+1 && el.scrollHeight<=el.clientHeight+1),
      "The compact controls and reading fit without nested scrollbars");
  }
  await options.click();
  await page.keyboard.press('Tab');
  assert.ok(await cameraView.evaluate(el=>el===document.activeElement));
  assert.ok(await chart.getByLabel('Reference layer').isVisible());
  await options.click();
  await size(1360,800,'87.5%');
  assert.deepEqual(await plot.boundingBox(),original);
  await close();
  await openSurface();
  assert.match(await id('surface-selection').innerText(), /20\.00 deg/);
  const camera = async () => JSON.parse(await plot.getAttribute('data-camera'));
  const home = await camera();
  const legend = chart.locator('.scale');
  const scaleBounds = await legend.boundingBox();
  const scroll = async steps => {
    await plot.dispatchEvent('wheel',{deltaY:steps*-100});
    await draw();
  };
  await scroll(3);
  assert.ok(Math.abs((await camera()).zoom-1.08**3)<1e-6);
  assert.deepEqual(await legend.boundingBox(),scaleBounds);
  await scroll(-3);
  assert.ok(Math.abs((await camera()).zoom-1)<1e-6);
  await scroll(30);
  const zoomed = await camera();
  assert.ok(zoomed.zoom>4);
  assert.deepEqual(await legend.boundingBox(),scaleBounds);
  await plot.press('Shift+ArrowRight');
  assert.ok((await camera()).dx>0);
  await plot.press('Home');
  assert.deepEqual(await camera(),home);

  // An edit elsewhere in this ROM should redraw only if shared bytes changed.
  await page.getByRole('searchbox').fill('Z Other');
  await id('table-0-3').click();
  await id('cell-0-0').waitFor();
  await draw();
  await plot.evaluate(el=>{
    const context=el.querySelector('canvas:last-of-type').getContext('webgl2');
    const clear=context.clear.bind(context);
    context.clear=(mask)=>{el.dataset.drawn='yes';clear(mask);};
  });
  const enter = async (cell,text) => {
    await cell.dispatchEvent('dblclick');
    await cell.locator('input').fill(text);
    await page.keyboard.press('Enter');
    await cell.filter({hasText:text}).waitFor();
    await draw();
  };
  await enter(id('cell-0-0'),'12');
  assert.equal(await plot.getAttribute('data-drawn'),null,'Independent bytes should leave the 3D scene alone');
  await enter(id('x-0'),'11');
  assert.equal(await plot.getAttribute('data-drawn'),'yes','A shared axis must redraw the plot');
  await page.keyboard.press('Control+z');
  await id('x-0').filter({hasText:'10'}).waitFor();
  await page.keyboard.press('Control+z');
  await id('cell-0-0').filter({hasText:'0'}).waitFor();
  await page.getByRole('searchbox').fill("ZZ precision");
  await id('table-0-4').click();
  await id('cell-0-0').filter({hasText:"0.21"}).click();
  await openSurface();
  await chart.getByTestId("surface-selection").getByText("0.21 g/s",{exact:true}).waitFor();
  await chart.getByLabel("Slice",{exact:true}).selectOption("Row");
  await chart.getByText(/0.21 g\/s/).first().waitFor();
}, ['--def', definition, '--open', image]);

assert.deepEqual(await readFile(image), expected);
console.log('Linked curves, real spacing, palette, short surface, restore, reopen, deep zoom and reset passed.');

// Same table in two ROMs must keep separate cameras, selections and frames.
const second = join(dir.path, 'second.bin');
await writeFile(second,expected);
await runPilot(async page => {
  page.setDefaultTimeout(5500);
  const id = name => page.getByTestId(name);
  const current = id('chart-window');
  const views = page.locator('.frame').filter({has:id('surface')});
  const camera = async chart => JSON.parse(await chart.getByTestId('plot').getAttribute('data-camera'));
  const stepped = chart => chart.getByRole('button',{name:'Stepped',exact:true});
  async function assertStepped(chart,expected){
    await chart.getByRole("button",{name:"View options",exact:true}).click();
    assert.equal(await stepped(chart).getAttribute('aria-pressed'),expected);
    await page.keyboard.press("Escape");
  }
  const cdp = await page.context().newCDPSession(page);
  const resize = (width,height) => cdp.send('Emulation.setDeviceMetricsOverride',
    {width,height,deviceScaleFactor:scale,mobile:false});
  await resize(500,350);
  await page.getByRole('button',{name:'ROMs',exact:true}).click();
  await id('rom-1').waitFor();
  await page.keyboard.press('Escape');
  await id('rom-1').waitFor({state:'hidden'});
  await resize(1000,700);
  await page.getByRole('searchbox').fill('Test Map');
  for (const i of [0,1]) {
    await id('table-'+i+'-2').click();
    await id('window-'+i+'-2').getByTestId('cell-'+i+'-0').click();
    await id('surface-toggle').click();
    await current.locator('[data-rendered=true]').waitFor();
  }
  assert.equal(await views.count(),2);
  const tabs = page.locator('.tabs div');
  assert.equal(await tabs.count(),4);
  const labels = tabs.locator('button:first-child .doc-title');
  await labels.nth(3).filter({hasText:/^T.*….*R2$/}).waitFor();
  assert.ok(await labels.evaluateAll(nodes=>nodes.every(node=>{
    const range=document.createRange();
    range.selectNodeContents(node);
    return range.getBoundingClientRect().width<=node.getBoundingClientRect().width+.5;
  })),"Visible tab text must fit including the ROM suffix");
  await page.keyboard.press('Control+Shift+Tab');
  await current.locator('[data-full$="linked.bin · R1"]').waitFor();
  await current.locator('[data-testid=plot]:focus').waitFor();
  await page.keyboard.press('Control+Tab');
  await current.locator('[data-full$="second.bin · R2"]').waitFor();
  await current.locator('[data-testid=plot]:focus').waitFor();
  await resize(1280,800);
  await page.getByRole('button',{name:'Window menu'}).click();
  await page.getByRole('button',{name:'Tile',exact:true}).click();
  const first = views.filter({hasText:'linked.bin'});
  const last = views.filter({hasText:'second.bin'});
  const grid = id('window-1-2');
  await grid.getByRole('button',{name:'Minimize',exact:true}).click();
  await grid.getByRole('grid').waitFor({state:'hidden'});
  await tabs.nth(1).locator('button').first().click();
  await grid.getByRole('grid').waitFor();
  const home = await camera(first);
  const widths = () => labels.evaluateAll(items=>items.map(el=>el.clientWidth));
  const clean = await widths();
  const geometry = async () => [
    await grid.locator('.scroll').boundingBox(),
    await last.getByTestId('plot').boundingBox()
  ];
  const resting = await geometry();
  const cell = id('cell-1-0');
  await cell.dblclick();
  await cell.locator('input').fill('15');
  assert.deepEqual(await geometry(),resting,'Typing must not move the grid or surface');
  await page.keyboard.press('Enter');
  await cell.filter({hasText:'15.00'}).waitFor();
  assert.deepEqual(await widths(),clean,'Unsaved dots must not resize the tab strip');
  assert.deepEqual(await geometry(),resting,'Unsaved edits must not move the grid or surface');
  assert.equal(await tabs.locator('[aria-label="Unsaved"]').count(),2);
  await page.keyboard.press('Control+z');
  await cell.filter({hasText:'-10.00'}).waitFor();
  assert.equal(await tabs.locator('[aria-label="Unsaved"]').count(),0);
  assert.deepEqual(await geometry(),resting,'Undo must not move the grid or surface');
  for(const chart of [first,last])await chart.getByRole("button",{name:"View options",exact:true}).click();
  assert.ok(await first.getByLabel("Projection").isHidden(),"Opening a second chart dismisses the first popover");
  const link=last.getByRole("button",{name:"Link cameras",exact:true});
  await link.click();
  await last.getByLabel("Camera view").selectOption("Top");
  await last.getByLabel("Projection").selectOption("Orthographic");
  assert.deepEqual(await camera(first),await camera(last));
  assert.equal(await first.getByLabel("Camera view").inputValue(),"Top");
  assert.equal(await first.getByLabel("Projection").inputValue(),"Orthographic");
  await first.getByTestId("plot").press("ArrowLeft");
  assert.equal(await last.getByLabel("Camera view").inputValue(),"Custom");
  await last.getByLabel("Camera view").selectOption("Isometric");
  await last.getByLabel("Projection").selectOption("Perspective");
  await link.click();
  assert.deepEqual(await camera(first),home);
  await stepped(last).click();
  await last.getByTestId('plot').press('Shift+ArrowRight');
  const moved = await camera(last);
  assert.notDeepEqual(moved,home);
  await first.getByRole('button',{name:'Minimize',exact:true}).click();
  await first.getByTestId('plot').waitFor({state:'hidden'});
  await tabs.nth(2).locator('button').first().click();
  await first.getByTestId('plot').waitFor();
  await first.locator('.caption').click();
  await current.filter({hasText:'linked.bin'}).waitFor();
  assert.deepEqual(await camera(first),home);
  await assertStepped(first,'false');
  assert.equal(await id('cell-0-0').getAttribute('aria-selected'),'true');
  await tabs.first().locator('button').last().click();
  await id('window-0-2').waitFor({state:'detached'});
  await page.keyboard.press('Control+Alt+2');
  await id('window-0-2').waitFor();
  await page.keyboard.press('Control+Alt+2');
  await id('rom-0').click();
  await page.getByRole('button',{name:'Close file',exact:true}).click();
  await id('rom-1').waitFor({state:'detached'});
  assert.equal(await views.count(),1);
  assert.deepEqual(await camera(last),moved);
  await assertStepped(last,'true');
  assert.equal(await id('cell-1-0').getAttribute('aria-selected'),'true');
  // Closing a table leaves its chart alive. Reopening the table reconnects it.
  await tabs.first().locator('button').last().click();
  await id('window-0-2').waitFor({state:'detached'});
  assert.equal(await views.count(),1);
  await id('table-0-2').click();
  await id('window-0-2').getByTestId('cell-1-0').waitFor();
  assert.deepEqual(await camera(last),moved);
  await assertStepped(last,'true');
  await id('cell-1-0').dblclick();
  await id('cell-1-0').locator('input').fill('-10.00');
  await page.keyboard.press('Control+Tab');
  await current.locator('[data-testid=plot]:focus').waitFor();
  assert.equal(await id('window-0-2').locator('input').count(),0);
  await page.keyboard.press('Control+F4');
  await views.waitFor({state:'detached'});
  await id('window-0-2').waitFor();
  assert.equal(await tabs.count(),1);
}, ['--def',definition,'--open',image,'--open',second]);
assert.deepEqual(await readFile(second),expected);
console.log('Two linked surfaces retain cameras, selection and mode across activation and ROM close.');
