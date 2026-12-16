import type {Area,Value,View} from "./document";
import {preciseText} from "./numeric.ts";

export function selectionStats(view:View,a:Area,raw:boolean) {
  let count=0,min=Infinity,max=-Infinity,sum=0;
  function add(v:Value){
    const x=raw?v.raw??v.real:v.real;
    if(!Number.isFinite(x))return;
    count++;
    min=Math.min(min,x);
    max=Math.max(max,x);
    sum+=x;
  }
  const width=view.x.length;
  if(a.cells)for(const i of a.cells)add(view.cells[Math.floor(i/width)][i%width]);
  else for(let r=a.top;r<=a.bottom;r++)for(let c=a.left;c<=a.right;c++)add(view.cells[r][c]);
  return {count,min,max,sum,mean:sum/count};
}

export type CopyFormat="selection"|"plain"|"raw"|"axes"|"transpose";
export function selectionText(view:View,a:Area,format:CopyFormat,display:(v:Value)=>string,raw=false) {
  const {top,left,bottom,right}=a;
  const include=a.cells?new Set(a.cells):null;
  const rows:string[][]=[];
  // The corner identifies the headers without shifting spreadsheet rows or columns.
  const headings=(axis:Value[])=>{
    const named=axis.some(v=>v.raw===null && (!v.text.trim() || !Number.isFinite(Number(v.text))));
    return axis.map(v=>(named?v.text:preciseText(v.text,v.real)).replace(/[\t\r\n]+/g," "));
  };
  const y=format==="axes"?headings(view.y):[];
  if(format==="axes")rows.push(["[SelectionAxes]",...headings(view.x).slice(left,right+1)]);
  for(let r=top;r<=bottom;r++){
    const row=format==="axes"?[y[r]]:[];
    for(let c=left;c<=right;c++){
      const v=view.cells[r][c];
      if(include&&!include.has(r*view.x.length+c))row.push(format==="selection"?"x":"");
      else if(format==="raw" || (format==="selection" && raw))row.push(v.raw===null?"":String(v.raw));
      else if(format==="selection" || format==="axes")row.push(preciseText(v.text,v.real));
      else row.push(display(v));
    }
    rows.push(row);
  }
  const result=format==="transpose"?rows[0].map((_,c)=>rows.map(row=>row[c])):rows;
  const header="["+(raw?"Raw":"")+"Selection"+(view.cells.length>1?"3D":"1D")+"]\n";
  return (format==="selection"?header:"")+result.map(row=>row.join("\t")).join("\n");
}
