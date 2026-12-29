import { invoke } from "@tauri-apps/api/core";

export type Position = { row: number | null; col: number | null };
export type Value = {
  address: number | null; width: number; raw: number | null; original_raw?:number;
  definition_address: number | null;
  endian: "little" | "big" | "";
  real: number; original_real: number; text: string; original: string;
  change?: "increase" | "decrease"; editable: boolean;
};
export type Entry = {address:number|null;  rows:number; cols:number; hidden?:boolean; section?:string; category: string; level:number; name: string; kind: "3D" | "2D" | "Scalar" | "Switch"; locked: boolean };
export function parameterKey(entry:Entry) {
  return JSON.stringify([entry.name,entry.category,entry.kind,entry.address]);
}
export type Region = { name:string; status:string; detail:string };

export function regionText({name,status,detail}:Region) {
  if(name==="Verify switch") return status==="on"?"Verify ON":status==="off"?"Verify OFF":"Verify unknown";
  const label=name.replace(/^Calibration\b/,"Cal");
  const count=name==="Calibration" && /^\d+\/\d+$/.test(detail)?" "+detail:"";
  return label+count+" "+(status==="ok"?"✓":status==="mismatch"?"✗":status);
}

export type EditReport = {changed:number;unchanged:number;rounded:number;limited:number;skipped:number};
export function editSummary(r:EditReport) {
  return [r.changed+" changed", ...(["rounded","limited","skipped","unchanged"] as const)
    .filter(k=>r[k]).map(k=>r[k]+" "+k)].join(" · ");
}

export type View = {
  id: number;
  name: string;
  table: string;
  revision: number;
  dirty: boolean;
  can_undo: boolean;
  can_redo: boolean;
  undo_depth: number;
  tables: Entry[];
  dirty_tables: number[];
  checkpoints: number[];
  since_checkpoint: number[];
  report?: EditReport;
  active: number;
  choices: string[];
  flags?:{name:string;position:number;on:boolean;editable:boolean}[];
  choice_bytes: string[];
  word?:{current:string;saved:string;endian:string;definition_address:number;offsets:number[]};
  storage: string;
  raw_signed: boolean | null;
  step:number;
  fine_increment: number;
  coarse_increment: number;
  scale: string;
  range: string;
  raw_range: string;
  path: string;
  needs_reference: boolean;
  can_reference: boolean;
  reference: boolean;
  read_only: boolean;
  external: boolean;
  definition: string;
  definition_path: string | null;
  definition_method: string | null;
  description: string;
  channels: (string | null)[];
  warnings: string[];
  checksum: string;
  size: number;
  regions: Region[];
  unit: string;
  x_label: string;
  folded_volts?:number[];
  y_label: string;
  x_unit: string;
  y_unit: string;
  cells: Value[][];
  x: Value[];
  y: Value[];
};

export type ImportMode="exact"|"axes"|"resample";
export type Operation = "add" | "subtract" | "multiply" | "divide" | "percent" | "set" | "interpolate" | "increment"
  | "horizontal" | "vertical" | "smooth" | "blend" | "rampx" | "rampy" | "normalize" | "clamp" | "row" | "column";
export type MathEdit={selection:Area; operation:Operation; amount:number; raw:boolean;end?:number; text?:string};
export type Area = {cells?:number[];top:number;left:number;bottom:number;right:number};
export function rectangle(a:Position,b:Position):Area|null {
  if (a.row === null || a.col === null || b.row === null || b.col === null) return null;
  return {top:Math.min(a.row,b.row),bottom:Math.max(a.row,b.row),left:Math.min(a.col,b.col),right:Math.max(a.col,b.col)};
}

type Draft = Position & { text: string; raw?: boolean; selection?: Area };
export type Action =
  | {kind:"scalar";index:number;text:string|null}
  | { kind: "edit"; draft: Draft }
  | ({kind:"revert_selection";selection?:Area} & Position)
  | { kind: "save"; draft: Draft | null; as_name?: string }
  | { kind: "select"; index: number }
  | { kind: "paste" | "rawpaste"; row: number; col: number; text: string }
  | ({kind:"transform"} & MathEdit)
  | { kind:"flag"; offset:number; on:boolean }
  | { kind: "reopen"; discard: boolean }
  | { kind: "undo" | "redo" | "revert" | "checkpoint" };

export function documents() {
  return invoke<View[]>("documents");
}

type Change = Position & { value:Value };
export type Applied = View & { patches?:Record<number, Change[]>;pasted?:number[] };

export function outline(indices:number[],width:number){
  const cells=new Set(indices);
  const result=new Map<number,string>();
  for(const i of cells){
    const right=(i+1)%width!==0 && cells.has(i+1),left=i%width!==0 && cells.has(i-1);
    const sides=[cells.has(i-width),right,cells.has(i+width),left];
    result.set(i,sides.map(joined=>joined?"none":"dashed").join(" "));
  }
  return result;
}

// Keep untouched rows and axes shared with the previous immutable snapshot.
export function patched(view:View, changes:Change[]) {
  let { x, y, cells } = view;
  for (const { row, col, value } of changes) {
    if (row === null) {
      if (x === view.x) x=x.slice();
      x[col!]=value;
    } else if (col === null) {
      if (y === view.y) y=y.slice();
      y[row]=value;
    } else {
      if (cells === view.cells) cells=cells.slice();
      if (cells[row] === view.cells[row]) cells[row]=cells[row].slice();
      cells[row][col]=value;
    }
  }
  return { x, y, cells };
}

export async function apply(doc:View, action:Action, windows:number[]=[]):Promise<Applied> {
  const { id, table, revision, tables } = doc;
  const update = await invoke<Omit<Applied,"tables"> & {tables?:Entry[]}>("apply", { id, table, revision, action, windows });
  if (update.patches) Object.assign(update, patched(doc, update.patches[doc.active]));
  return { ...update, tables: update.tables ?? tables };
}

export function read(view: View, { row, col }: Position) {
  if (row === null) return view.x[col!];
  if (col === null) return view.y[row];
  return view.cells[row][col];
}

export function hex(value: number, digits = 4) {
  return "0x" + value.toString(16).toUpperCase().padStart(digits, "0");
}

import {differenceScale} from "./theme";
import {preciseText} from "./numeric";
export {heat,differenceScale, palettes, type Palette} from "./theme";

export type Reference={id:number;index:number;name:string;cells?:Value[][];issue:string};

export function comparisonDetail(current:number,source:number){
  const percent=compareValue(current,source,true,12);
  return compareValue(current,source,false,12)+" · "+percent+(percent==="From zero"?" (percentage undefined)":"");
}

export function differences(view:View,ref:Pick<Reference,"name"|"cells"|"issue">|"original",raw:boolean,percent:boolean,light:boolean){
  const name=ref==="original"?"Revert point":ref.name;
  const issue=ref==="original"?"":ref.issue;
  let extent=0, changed=false;
  const rows=view.cells.map((cells,r)=>cells.map((v,c)=>{
    const other=ref==="original"?v:ref.cells?.[r]?.[c];
    const current=raw?v.raw??v.real:v.real;
    const description="Current "+(raw?"raw ":"")+current+" · "+name;
    if(!other)return {delta:NaN,label:"—",title:description+(ref==="original" || ref.cells?" · No matching cell":" · Loading…")};
    const source=ref==="original"?(raw?v.original_raw??current:v.original_real):(raw?other.raw??other.real:other.real);
    const sourceLabel=raw?"raw "+source:preciseText(ref==="original"?v.original:other.text,source);
    const title=description+" · "+sourceLabel;
    if(issue)return {delta:NaN,label:"",title:title+" · "+issue};
    const absolute=current-source;
    if(absolute!==0)changed=true;
    const delta=percent && absolute!==0 ? 100*absolute/Math.abs(source) : absolute;
    if(Number.isFinite(delta))extent=Math.max(extent,Math.abs(delta));
    const label=compareValue(current,source,percent);
    return {delta,label,title:title+" · Δ "+comparisonDetail(current,source)};
  }));
  const {stops,style}=differenceScale(light,extent);
  const unavailable="background:repeating-linear-gradient(135deg,var(--panel) 0 4px,var(--bar) 4px 8px);color:var(--text)";
  const cells=rows.map(row=>row.map(({delta,label,title})=>({
    label,title,direction:delta>0?"up":delta<0?"down":undefined,
    style:issue?"":Number.isFinite(delta)?style(delta):unavailable
  })));
  return {name,cells,extent,stops,issue,changed};
}

export function sparseArea(cells:Set<number>,width:number):Area {
  const area:Area={top:Infinity,left:Infinity,bottom:0,right:0};
  for(const i of cells){
    const row=Math.floor(i/width),col=i%width;
    area.top=Math.min(area.top,row);
    area.left=Math.min(area.left,col);
    area.bottom=Math.max(area.bottom,row);
    area.right=Math.max(area.right,col);
  }
  if(cells.size!==(area.right-area.left+1)*(area.bottom-area.top+1))area.cells=[...cells];
  return area;
}

export function compareValue(current:number,source:number,percent:boolean,digits=5) {
  if(percent && source===0) return current===0?"0%":"From zero";
  const delta=(current-source)*(percent?100/Math.abs(source):1);
  return (delta>0?"+":"")+Number(delta.toPrecision(digits))+(percent?"%":"");
}
