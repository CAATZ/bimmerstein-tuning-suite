import { test } from 'node:test';
import assert from 'node:assert/strict';
import { axisPositions, coarseTicks, stepEdges, surfaceModel } from '../src/surface.ts';
import { scaleLabels } from '../src/numeric.ts';

const values = numbers => numbers.map(n => ({ text: String(n), real: n }));
const view = {
  x: values([0, 2, 10]), y: values([10, 20]),
  cells: [values([-5, 12, 8]), values([3, 0, 8])],
};
const defaults = { flipX: false, flipY: false, stepped: false };

test('real spacing, descending axes and repeated pads stay ordered without changing the labels', () => {
  assert.deepEqual(axisPositions([0, 1, 10]), [0, 1, 10]);
  assert.deepEqual(axisPositions([10, 1, 0]), [0, 9, 10]);
  assert.deepEqual(axisPositions([5, 5, 5]), [0, 5, 10]);
  const pads = [25, 175, 369, 544, 694, 694, 694];
  const result = axisPositions(pads);
  assert.equal(result[0], 0);
  assert.equal(result.at(-1), 10);
  assert.ok(result.slice(1).every((n, i) => result[i] < n));
  assert.deepEqual(coarseTicks(25, 694), [100, 200, 300, 400, 500, 600]);
  assert.deepEqual(pads, [25, 175, 369, 544, 694, 694, 694]);
});

test('stepped tiles jump at actual midpoints and have four equal-height corners', () => {
  assert.deepEqual(stepEdges([0, 2, 10]), [-0.5, 1, 1, 6, 6, 10.5]);
  const mesh = surfaceModel(view, { ...defaults, stepped: true });
  assert.deepEqual(mesh.heights, [
    [3, 3, 0, 0, 8, 8], [3, 3, 0, 0, 8, 8],
    [-5, -5, 12, 12, 8, 8], [-5, -5, 12, 12, 8, 8],
  ]);
});

test('shared guide ticks include decimal boundaries in either direction without inventing endpoints', () => {
  assert.deepEqual(coarseTicks(0,.3,5,false),[0,.1,.2,.3]);
  assert.deepEqual(coarseTicks(.3,-.3,6,false),[.3,.2,.1,0,-.1,-.2,-.3]);
  assert.deepEqual(coarseTicks(-.3,.299,6,false),[-.3,-.2,-.1,0,.1,.2]);
  assert.deepEqual(coarseTicks(.3,.6,4,false),[.3,.4,.5,.6]);
  const fine=coarseTicks(1000000,1000000.0002,4,false);
  assert.equal(new Set(fine).size,5);
  assert.deepEqual(scaleLabels([1000,1000.25,1000.5,1001],3),["1000","1000.25","1000.5","1001"]);
  assert.deepEqual(scaleLabels([10000001,10000002],6),["10000001","10000002"]);
});

test('folded and irregular axes use actual breakpoint positions, including both ends', () => {
  const x=values(Array.from({length:16},(_,i)=>i*2/100)),y=values([0,.32,1.26,4.7]);
  const cells=y.map(()=>x);
  for(const flip of [true,false]){
    const m=surfaceModel({x,y,cells},{...defaults,flipX:flip,flipY:flip});
    for(const [axis,points] of [[m.x,x],[m.y,y]]){
      assert.equal(axis.ticks.length,points.length);
      points.forEach((p,i)=>assert.deepEqual(axis.ticks[axis.index(i)],{value:p.real,at:axis.point(i)}));
    }
  }
});

test('XY ticks use real breakpoints on narrow or constant axes', () => {
  assert.deepEqual(coarseTicks(1, 2), [1, 2]);
  assert.deepEqual(coarseTicks(20, 0), [20, 15, 10, 5, 0]);
  assert.deepEqual(coarseTicks(-4.9, -3.9), [-4]);
  const narrow = { ...view, x: values([2.30, 2.31, 2.32]) };
  const plotted = surfaceModel(narrow, defaults);
  assert.deepEqual(plotted.x.ticks.map(t=>t.value), [2.3,2.31,2.32]);
  assert.deepEqual(surfaceModel(narrow,{...defaults,flipX:true}).x.ticks.map(t=>t.value),
    [2.32,2.31,2.3]);
  assert.ok(Math.abs(plotted.x.point(1))<1e-12);
  const repeated = surfaceModel({...view, x: values([2.5,2.5,2.5])},defaults);
  assert.deepEqual(repeated.x.ticks, [{value:2.5, at:repeated.x.point(0)}]);
  assert.deepEqual(coarseTicks(0,15,6,false),[0,2.5,5,7.5,10,12.5,15]);
});

test('Y starts reversed, table coordinates stay linked in all display modes', () => {
  const initial = surfaceModel(view, defaults);
  assert.deepEqual(initial.heights, [[3, 0, 8], [-5, 12, 8]]);
  for (const flipX of [false, true]) for (const flipY of [false, true]) {
    for (const stepped of [false, true]) {
      const m = surfaceModel(view, { flipX, flipY, stepped });
      for (const row of [0, 1]) for (const col of [0, 1, 2]) {
        const [x, y, z] = m.point(row, col);
        assert.deepEqual(m.pick(x, y), { row, col });
        assert.equal(z, m.z(Number(view.cells[row][col].text)));
      }
    }
  }
});

test('a live edit can expand vertical limits, restoring its old value keeps the expanded scale', () => {
  const first = surfaceModel(view, defaults);
  const edited = structuredClone(view);
  edited.cells[0][1].text = '600';
  edited.cells[0][1].real = 600;
  const second = surfaceModel(edited, defaults, first.limits);
  assert.ok(second.limits.max > 600);
  assert.equal(second.limits.min, first.limits.min);
  assert.deepEqual(surfaceModel(view, defaults, second.limits).limits, second.limits);
});

test('plot geometry uses decoded values even when the rendered strings are rounded', () => {
  const rounded = structuredClone(view);
  rounded.x[1].text = '0';
  rounded.cells[0][1].text = '0';
  const m = surfaceModel(rounded, defaults);
  assert.equal(m.x.point(1), m.x.point(0) + (m.x.point(2) - m.x.point(0)) * 0.2);
  assert.equal(m.high, 12);
});
