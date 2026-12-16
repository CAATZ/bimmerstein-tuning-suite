import type {Position,Value,View} from "./document";
export type ReferenceLayer="Values"|"Original"|"Source"|"Delta"|"Source delta";
export type EditPoint=(p:Position,value:number)=>void;
export type ChartSource={name:string;cells:Value[][]};
type Units=Pick<View,"unit"|"x_unit"|"y_unit">;

function unitKey(label:string){
  // A definition's range annotation does not change the physical unit.
  // Preserve SI prefixes and bracketed units such as "Load [V]".
  const unit=label.trim().replace(/\s*\[\s*(?:limit|range|min|max)\s*=[^\]]+\]$/i,"").trim();
  if(/^kg\s*\/\s*hr?$/i.test(unit))return "kg/h";
  if(/^rpm$/i.test(unit))return "rpm";
  return unit;
}
export function sameUnit(a:string,b:string){
  return unitKey(a)===unitKey(b);
}
export function comparisonIssue(a:Units,b:Units){
  for(const key of ["unit","x_unit","y_unit"] as const){
    if(!sameUnit(a[key],b[key])){
      const axis=key==="unit"?"":key==="x_unit"?"X ":"Y ";
      return "Units differ · "+axis+(a[key]||"unspecified")+" vs "+(b[key]||"unspecified");
    }
  }
  return "";
}
export const home={azimuth:131.3,elevation:32.9,zoom:1,dx:0,dy:0,orthographic:false};
export type CameraView=typeof home;
export const directions=[
  {name:"Isometric",azimuth:home.azimuth,elevation:home.elevation},
  {name:"Top",azimuth:-90,elevation:90},
  {name:"Front",azimuth:-90,elevation:0},
  {name:"Side",azimuth:0,elevation:0}
];
export function cameraName(view:CameraView){
  return directions.find(p=>p.azimuth===view.azimuth && p.elevation===view.elevation)?.name??"Custom";
}

export function series(cells:Value[][],layer:ReferenceLayer,source?:ChartSource){
  const linked=layer==="Source"||layer==="Source delta";
  const delta=layer==="Delta"||layer==="Source delta";
  if(layer==="Values"||linked&&!source)return {cells};
  const reference=linked?source!.cells:cells.map(row=>row.map(v=>({...v,real:v.original_real,text:v.original})));
  if(!delta)return {cells,reference};
  return {cells:cells.map((row,r)=>row.map((v,c)=>{
    const real=v.real-reference[r][c].real;
    return {...v,real,text:(real>0?"+":"")+Number(real.toPrecision(6))};
  })),delta:true};
}

// Dragging previews a number only. Rust performs conversion and validation on release.
export function dragValue(view:View,p:Position,dy:number,span:number,height:number){
  const value=view.cells[p.row!][p.col!].real;
  const step=view.step||1;
  const amount=-dy*(span||step*32)/Math.max(1,height);
  return Number((value+Math.round(amount/step)*step).toPrecision(14));
}

export function slice<T>(cells:T[][],p:Position,column:boolean){
  return column?cells.map(row=>row[p.col??0]):cells[p.row??0];
}
