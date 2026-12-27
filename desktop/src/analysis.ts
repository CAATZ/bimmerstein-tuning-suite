import { fixedEven } from "./numeric.ts";
import { invoke } from "@tauri-apps/api/core";
import type { Operation, View } from "./document";
import factory from "./maf-catalog.json" with { type: "json" };

export type LimitedCell = {index:number;requested:number;stored:number};
export type Preview = {
  calculated:number[]; limited:LimitedCell[]; changed_cells:number[]; rounded_cells:number[]; blocked:string|null;
  source: number[]; values: number[]; x: number[]; y: number[]; volts: number[];
  marked: number[]; warnings: string[]; changed: number;axes_changed:number;rounded:number;
};
export type Review = { token: number; preview: Preview; can_undo?:boolean; can_redo?:boolean };
export type Revision = {kind:"edit";changes:[number,number][]} | {kind:"undo"|"redo"}
  | {kind:"adjust";selected:number[];operation:Operation;amount:number};
export type Transfer = {
  id:string; display_name:string; default_tube_diameter_in:number; flow_values_kg_per_hr:number[];
};
export function preview({id, revision, table}: View, request: object) {
  return invoke<Review>("preview", {id, revision, table, request});
}
export function applyPreview({id, revision, table}: View, token: number) {
  return invoke<View>("apply_preview", {id, revision, table, token});
}

export async function revisePreview({id,revision,table}:View, review:Review, action:Revision):Promise<Review>{
  const {token,values,changed,can_undo,can_redo,limited,changed_cells}=await invoke<{
    limited:LimitedCell[];changed_cells:number[];
    token:number;values:number[];changed:number;can_undo:boolean;can_redo:boolean;
  }>("revise_preview",{id,revision,table,token:review.token,action});
  return {token,can_undo,can_redo,preview:{...review.preview,values,changed,limited,changed_cells}};
}

// Read both tables at their intrinsic widths before stretching either one.
// The first row includes the frozen column, whose width is set by the row labels.
export function sizeTables(tables:HTMLTableElement[],pixels:number){
  for(const table of tables)table.style.fontSize=pixels+"px";
  if(tables.length!==2)return;
  const headers=tables.map(table=>table.rows[0].cells);
  for(const table of tables){
    table.style.width="min-content";
    for(const cell of table.rows[0].cells)cell.style.minWidth="";
  }
  const widths=Array.from(headers[0],(cell,i)=>Math.max(
    cell.getBoundingClientRect().width,headers[1][i].getBoundingClientRect().width));
  for(const table of tables){
    table.style.width="";
    widths.forEach((w,i)=>table.rows[0].cells[i].style.minWidth=w+"px");
  }
}

// Measure populated grids without old scrollbars. Import and transfer previews
// keep the preferred size as their upper bound.
export function fitZoom(viewport:HTMLElement,font:number,minimum=20,reference?:HTMLElement,maximum=100){
  const panes=reference?[viewport,reference]:[viewport];
  const tables=panes.map(p=>p.querySelector("table")!);
  const overflow=panes.map(p=>p.style.overflow);
  const fits=(value:number)=>{
    sizeTables(tables,font*value/100);
    return panes.every((pane,i)=>{
      const box=tables[i].getBoundingClientRect();
      return box.width<=pane.clientWidth && box.height<=pane.clientHeight;
    });
  };
  for(const pane of panes)pane.style.overflow="hidden";
  let low=minimum,high=maximum;
  if(fits(high))low=high;
  else if(fits(low)){
    while(high-low>1){
      const mid=Math.floor((low+high)/2);
      if(fits(mid))low=mid;
      else high=mid;
    }
    fits(low);
  }
  panes.forEach((pane,i)=>pane.style.overflow=overflow[i]);
  return low;
}

export function number(text: string) {
  if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(text.trim()) || !Number.isFinite(Number(text))) {
    throw new Error("Enter a finite decimal number.");
  }
  return Number(text);
}
export function numbers(text: string, length: number) {
  const words = text.trim().split(/[\s,;]+/);
  if (words.length !== length) throw new Error(`Expected ${length} values. Received ${words.length}.`);
  return words.map(number);
}

export async function loadTransfers(){
  const saved=await invoke<Transfer[]|null>("maf_transfers");
  // An intentionally empty profile wins. Keep edits separate from the bundled defaults.
  return saved ?? structuredClone(factory.records);
}
export const saveTransfers = (records:Transfer[]) => invoke<void>("save_maf_transfers",{records});

export function mergeTransfers(current:Transfer[], incoming:Transfer[]) {
  const merged=new Map(current.map(row=>[row.id,row]));
  for(const row of incoming)merged.set(row.id,row);
  return [...merged.values()];
}

// Normalize shipped and user-managed v1 catalogs into the Python user file format.
export function catalog(text: string,current:Transfer[] = []) {
  const doc = JSON.parse(text);
  if (doc?.catalog_version !== "v1" || !Array.isArray(doc.records))
    throw new Error("Choose a v1 MAF transfer catalog.");
  const ids = new Set<string>();
  const existing=new Set(current.map(record=>record.id));
  const replacements=new Set<string>();
  const records:Transfer[]=[];
  const issues:{row:number;id:string;reason:string}[]=[];
  let duplicates=0;
  for (const [index,item] of doc.records.entries()) {
    const row=item??{};
    const { id, display_name: name, flow_values_kg_per_hr: source, voltage_unit, flow_unit } = row;
    const diameter = row.default_tube_diameter_in ?? (typeof id === "string" && doc.default_tube_diameters_in?.[id]);
    let reason="";
    if(typeof id!=="string" || !id.trim())reason="Missing ID";
    else if(ids.has(id)){duplicates++;reason="Duplicate ID · first valid record kept";}
    else if(typeof name!=="string" || !name.trim())reason="Missing name";
    else if(!Number.isFinite(diameter) || diameter<=0)reason="Expected a positive diameter in inches";
    else if((voltage_unit!==undefined && voltage_unit!=="V") || (flow_unit!==undefined && flow_unit!=="kg/hr"))
      reason="Expected V and kg/hr";
    else if(!Array.isArray(source) || source.length!==256 || !source.every(Number.isFinite))
      reason="Expected 256 finite flow values";
    if(reason){
      issues.push({row:index+1,id:typeof id==="string"?id:"",reason});
      continue;
    }
    ids.add(id);
    if(existing.has(id))replacements.add(id);
    records.push({id, display_name:name, flow_values_kg_per_hr:source, default_tube_diameter_in:diameter});
  }
  return {records,issues,duplicates,replacements};
}

// Fold the canonical 0–4.98 V grid exactly as the Python transfer editor does.
export const transferVolts = Array.from({length:256}, (_,i)=>Math.round(i*500/256)/100);
// Keep familiar display formatting when it represents the value exactly.
export function transferLabel(value:number) {
  const text=fixedEven(value,2);
  return Number(text)===value?text:String(value);
}
export function transferCopy(values:number[], selection?:[number,number]) {
  return studioCopy(values.map(transferLabel),transferVolts.slice(0,16),
    transferVolts.filter((_,i)=>i%16===0),selection && rectangle(...selection,16));
}

export function transferPaste(values:number[], text:string, a:number, b:number) {
  return studioPaste(values,text,16,[a,b]).values;
}

// Python exports breakpoint labels with .17g, independent of displayed precision.
function axis(value:number){
  const [digits,power]=value.toExponential(16).split("e");
  const exponent=Number(power);
  if(exponent < -4 || exponent >= 17)
    return digits.replace(/\.?0+$/,"")+"e"+(exponent<0?"-":"+")+String(Math.abs(exponent)).padStart(2,"0");
  return fixedEven(value,16-exponent).replace(/(\.\d*?)0+$/,"$1").replace(/\.$/,"");
}

function bounds(selection:number[],width:number){
  let top=Infinity,left=Infinity,bottom=0,right=0;
  for(const i of selection){
    const row=Math.floor(i/width),col=i%width;
    top=Math.min(top,row);bottom=Math.max(bottom,row);
    left=Math.min(left,col);right=Math.max(right,col);
  }
  return {top,left,bottom,right};
}

export function studioCopy(labels:string[],x:number[],y:number[],selection?:number[]){
  if(!selection){
    if(!y.length)return ["[Table2D]",x.map(axis).join("\t"),labels.join("\t")].join("\n");
    return ["[Table3D]","\t"+x.map(axis).join("\t"),...y.map((v,r)=>
      axis(v)+"\t"+labels.slice(r*x.length,(r+1)*x.length).join("\t"))].join("\n");
  }
  if(!selection.length)return "";
  const {top,left,bottom,right}=bounds(selection,x.length);
  const selected=new Set(selection),lines=[y.length?"[Selection3D]":"[Selection1D]"];
  for(let r=top;r<=bottom;r++){
    const line=[];
    for(let c=left;c<=right;c++){
      const i=r*x.length+c;
      line.push(selected.has(i)?labels[i]:"x");
    }
    lines.push(line.join("\t"));
  }
  return lines.join("\n");
}

export function diameter(value:string, from:string, to:string) {
  const mm: Record<string,number> = { in:25.4, mm:1, cm:10, m:1000 };
  const converted = number(value) * mm[from] / mm[to];
  if (!Number.isFinite(converted)) throw new Error("Check both diameters.");
  return String(Number(converted.toPrecision(15)));
}

export function studioPaste(values:number[],text:string,width:number,selection:number[],cursor=0){
  const header=text.match(/^[\t ]*\[(\w+)\][\t ]*(?:\r?\n)?/);
  if(header?.[1].startsWith("RawSelection"))throw new Error("Copy scaled values before pasting here.");
  const axes=text.startsWith("[SelectionAxes]\t");
  const lines=text.slice(axes?0:header?.[0].length??0).trimEnd().split(/\r?\n/).map(row=>row.split("\t"));
  if(axes){
    lines.shift();
    for(const row of lines)row.shift();
  }
  const result=values.slice(),touched:number[]=[];
  let skipped=0,outside=0;
  const place=(i:number,word:string)=>{
    if(i>=values.length){outside++;return;}
    if(!word.trim() || !Number.isFinite(Number(word))){skipped++;return;}
    result[i]=Number(word);
    touched.push(i);
  };
  if(header?.[1]==="Table3D"){
    const axes = !lines[0][0].trim() || lines[1]?.length > lines[0].length;
    if (axes) lines.shift();
    const start = axes ? 1 : 0;
    lines.forEach((row,r)=>row.slice(start).forEach((word,c)=>c>=width?outside++:place(r*width+c,word)));
  }else if(header?.[1].startsWith("Table")){
    const words=header[1]==="Table2D"?lines.at(-1)!:lines.flat();
    words.forEach((word,i)=>place(i,word));
  }else{
    const {top,left}=bounds(selection.length?selection:[cursor],width);
    lines.forEach((row,r)=>row.forEach((word,c)=>left+c>=width?outside++:place((top+r)*width+left+c,word)));
  }
  return {values:result,touched,skipped,outside};
}

export function pasteSummary({touched,skipped,outside}:ReturnType<typeof studioPaste>){
  return ["Pasted "+touched.length+(touched.length===1?" cell":" cells"),skipped && skipped+" skipped",outside && outside+" outside the table"].filter(Boolean).join(" · ");
}

export function rectangle(a: number, b: number, width: number) {
  const first = Math.floor(Math.min(a,b)/width);
  const last = Math.floor(Math.max(a,b)/width);
  const result = [];
  for (let row = first; row <= last; row++) {
    for (let col = Math.min(a%width,b%width); col <= Math.max(a%width,b%width); col++)
      result.push(row*width+col);
  }
  return result;
}

export function expand(selection:number[], width:number, height:number) {
  const next = new Set<number>();
  for (const i of selection) {
    const col=i%width, row=Math.floor(i/width);
    for (let r=Math.max(0,row-1);r<=Math.min(height-1,row+1);r++)
      for(let c=Math.max(0,col-1);c<=Math.min(width-1,col+1);c++)
        next.add(r*width+c);
  }
  return Array.from(next);
}
