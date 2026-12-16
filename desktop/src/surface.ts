import type { Value, View } from "./document";

export const box = { x: 1.28, y: 1, z: 0.82 };
export type Display = { flipX: boolean; flipY: boolean; stepped: boolean };
type Range = { min: number; max: number };

// Keep the original labels intact. Only the plot gets tiny visible gaps for padding.
export function axisPositions(values: number[]) {
  const low = Math.min(...values);
  const high = Math.max(...values);
  if (values.length < 2) return values.map(() => 0);
  if (low === high) return values.map((_, i) => 10 * i / (values.length - 1));
  const descending = values.at(-1)! < values[0];
  const p = values.map(v => (descending ? high - v : v - low) / (high - low) * 10);
  if (p.every((n, i) => !i || n > p[i - 1])) return p;
  const gap = Math.min(0.08, 1 / (p.length - 1));
  for (let i = 1; i < p.length; i++) p[i] = Math.max(p[i], p[i - 1] + gap);
  return p.map(n => (n - p[0]) / (p.at(-1)! - p[0]) * 10);
}

export function stepEdges(p: number[]) {
  const edges = [p[0] - Math.min(0.5, (p[1] - p[0]) / 2)];
  for (let i = 1; i < p.length; i++) {
    const midpoint = (p[i - 1] + p[i]) / 2;
    edges.push(midpoint, midpoint);
  }
  edges.push(p.at(-1)! + Math.min(0.5, (p.at(-1)! - p.at(-2)!) / 2));
  return edges;
}

export function coarseTicks(start: number, end: number, target = 7, whole = true) {
  if (start === end) return [start];
  const low = Math.min(start, end);
  const high = Math.max(start, end);
  const raw = Number(Math.max(whole ? 1 : 0, (high - low) / target).toPrecision(15));
  if(!raw || !Number.isFinite(raw))return [start,end];
  const power = 10 ** Math.floor(Math.log10(raw));
  const tolerance=Number.EPSILON*Math.max(Math.abs(low),Math.abs(high))/target;
  const step = [1, 2, 2.5, 5, 10].map(k => k * power)
    .find(n => n >= raw-tolerance && (!whole || Number.isInteger(n))) ?? raw;
  const ticks: number[] = [];
  // Normalize the decimal grid before comparing its endpoints (3 × .1 > .3).
  const first = Math.ceil(Number((low / step).toPrecision(15)));
  for (let i = 0; i <= target; i++) {
    const tick = Number(((first + i) * step).toPrecision(15));
    if(tick>high)break;
    if(tick>=low && tick!==ticks.at(-1))ticks.push(tick);
  }
  if(!whole && ticks.length<2)return [start,end];
  return start > end ? ticks.reverse() : ticks;
}

function axis(data: Value[], size: number, reverse: boolean, stepped: boolean) {
  const index = (i: number) => reverse ? data.length - 1 - i : i;
  let values = data.map(v => v.real);
  if (values.some(v => !Number.isFinite(v))) values = data.map((_, i) => i);
  if (reverse) values.reverse();
  const positions = axisPositions(values);
  const offset = (p: number) => (p / 10 - 0.5) * size * 0.88;
  // Labels and minor ticks share the mesh's positions, even for irregular or padded axes.
  const ticks = values.flatMap((value,i)=>{
    if(i && value===values[i-1])return [];
    const text=data[index(i)].text;
    const label=text && !Number.isFinite(Number(text))?text:undefined;
    return [{value,at:offset(positions[i]),...(label?{label}:{})}];
  });
  return {
    index,
    mesh: (stepped ? stepEdges(positions) : positions).map(offset),
    point: (i: number) => offset(positions[index(i)]),
    nearest(n: number) {
      const distance = (i: number) => Math.abs(offset(positions[i]) - n);
      return index(positions.reduce((best, _, i) => distance(i) < distance(best) ? i : best, 0));
    },
    ticks,
  };
}

// Values are decoded by the engine. Projection, display flips and duplicated step
// vertices are presentation-only and never enter editing or history.
export function surfaceModel(view: Pick<View, "x" | "y" | "cells">, mode: Display, previous?: Range, shared?:Range) {
  const { flipX, flipY, stepped } = mode;
  if (view.x.length < 2 || view.y.length < 2) throw Error("A surface needs both axes.");
  const values = view.cells.map(row => row.map(v => v.real));
  let low = Infinity, high = -Infinity;
  for (const row of values) for (const v of row) {
    if (!Number.isFinite(v)) throw Error("A numeric table is required.");
    low = Math.min(low, v);
    high = Math.max(high, v);
  }
  if(shared){low=Math.min(low,shared.min);high=Math.max(high,shared.max);}
  const pad = low === high ? Math.max(1, Math.abs(low) * 0.05) : (high - low) * 0.04;
  const center = (low + high) / 2;
  const span = (high - low + pad * 2) / 0.88;
  const limits = previous ? {
    min: low < previous.min ? low - pad : previous.min,
    max: high > previous.max ? high + pad : previous.max,
  } : { min: center - span / 2, max: center + span / 2 };
  const z = (n: number) => ((n - limits.min) / (limits.max - limits.min) - 0.5) * box.z;
  const x = axis(view.x, box.x, flipX, stepped);
  const y = axis(view.y, box.y, !flipY, stepped);
  const source = (i: number) => stepped ? Math.floor(i / 2) : i;
  const heights = y.mesh.map((_, row) =>
    x.mesh.map((_, col) => values[y.index(source(row))][x.index(source(col))]));
  return {
    x, y, z, limits, low, high, heights,
    point(row: number, col: number): [number, number, number] {
      return [x.point(col), y.point(row), z(values[row][col])];
    },
    pick(a: number, b: number) { return { row: y.nearest(b), col: x.nearest(a) }; },
  };
}

export type SurfaceModel = ReturnType<typeof surfaceModel>;
