import {fixedEven,preciseText,stepDigits} from "./numeric.ts";
import type { View, Value } from "./document";

export type Rect = { x:number; y:number; width:number; height:number };
// Allow for the caption controls and both edges of a minimized window.
export const minimizedHeight=(scale:number)=>Math.max(28,Math.ceil(22*scale))+2;
export type Placement = { mode:"normal"|"minimized"|"maximized"; preferred?:Rect; layout?:{kind:"Tile"|"Cascade"; slot:number; count:number} };

export function label(v:Value, raw:boolean, step=0) {
  if(raw && v.raw!==null)return String(v.raw);
  if(!step){
    // Preserve the definition's readable rounding for recurring fractions.
    // Short decimals and values rounded to zero should remain visible.
    const short=Number(v.real.toPrecision(7));
    if(Number(v.text)!==0 && short!==Number(v.real.toPrecision(15)))return v.text;
    return preciseText(v.text,short);
  }
  if(!/^-?\d+(\.\d+)?$/.test(v.text))return v.text;
  // Rounding to half a storage step can give two adjacent values the same
  // caption, particularly when the scale includes a fractional offset.
  const needed=stepDigits(step);
  const dot=v.text.indexOf(".");
  const text=needed && (dot<0 || v.text.length-dot-1<needed)?fixedEven(v.real,needed):v.text;
  const displayed=Number(text);
  const error=Math.abs(displayed-v.real);
  return (displayed===0 && v.real!==0) || (error>0 && error+Number.EPSILON*Math.abs(v.real)>=step/2)
    ? String(Number(v.real.toPrecision(15))) : text;
}

const context=document.createElement("canvas").getContext("2d")!;

// Match Qt's middle elision so both the table and ROM suffix remain visible.
export function elideMiddle(text:string,width:number,scale:number) {
  if(!width)return text;
  context.font=12*scale+'px "Segoe UI"';
  if(Math.round(context.measureText(text).width)<=width)return text;
  // Leave a pixel for fractional advances so native clipping keeps the ROM suffix.
  const fits=(label:string)=>context.measureText(label).width<=width-1;
  const chars=Array.from(text);
  const shorten=(n:number)=>chars.slice(0,n>>1).join("")+"…"+chars.slice(chars.length-Math.ceil(n/2)).join("");
  let low=0,high=chars.length;
  while(high-low>1){
    const mid=(low+high)>>1;
    if(fits(shorten(mid)))low=mid;
    else high=mid;
  }
  return shorten(low);
}

function fixedAxis(value:number,digits:number) {
  const text=fixedEven(value,digits);
  return text.startsWith("-") && Number(text)===0?text.slice(1):text;
}

export function axisLabels(axis:Value[],raw:boolean) {
  // A categorical axis may mix numbers with names. Its decoded numbers are
  // indices, so keep all the original labels together.
  if(axis.some(v=>v.raw===null && (!v.text.trim() || !Number.isFinite(Number(v.text)))))
    return axis.map(v=>v.text);
  const labels=axis.map(v=>label(v,raw));
  if(!raw && new Set(labels).size<new Set(axis.map(v=>v.real)).size)
    return studioAxis(axis.map(v=>v.real));
  return labels;
}

export function studioAxis(values:number[]){
  // Keep the seven significant digits used in Studio, with a common decimal
  // column. Increase precision when two different breakpoints would collide.
  const rounded=values.map(v=>Number(v.toPrecision(7)));
  const digits=rounded.reduce((d,v)=>Math.max(d,String(v).split(".")[1]?.length??0),0);
  if(rounded.some(v=>String(v).includes("e")))return values.map(String);
  return breakpointLabels(values,digits);
}

export function breakpointLabels(values:number[],minimum=0){
  const distinct=new Set(values).size;
  for(let digits=minimum;digits<=12;digits++){
    const labels=values.map(n=>fixedAxis(n,digits));
    if(new Set(labels).size===distinct && labels.every((text,i)=>values[i]===0 || Number(text)!==0))return labels;
  }
  return values.map(String);
}

// Curves can have hundreds of labels. Immutable axes survive value edits,
// and dropping the last view releases their measurements.
const axes=new WeakMap<Value[],{raw:boolean;scale:number;labels:string[];pixels:number[]}>();
function measureAxis(axis:Value[],raw:boolean,scale:number) {
  const cached=axes.get(axis);
  if(cached && cached.raw===raw && cached.scale===scale)return cached;
  const labels=axisLabels(axis,raw);
  const pixels=labels.map(text=>Math.ceil(context.measureText(text).width));
  const result={raw,scale,labels,pixels};
  axes.set(axis,result);
  return result;
}

// Only shorten the comparison readout. Hover and the Inspector retain the full detail.
export function compactComparison(text:string,limit:number){
  if(text.length<=limit)return text;
  if(text==="From zero")return limit>=3?"n/a":"∅";
  const percent=text.endsWith("%");
  const value=Number(percent?text.slice(0,-1):text);
  if(!Number.isFinite(value))return "…";
  if(value===0)return "0";
  const sign=text.startsWith("+")?"+":value<0?"-":"";
  const magnitude=Math.abs(value);
  // The legend also identifies percent columns. Keep the unit in the cell
  // whenever it fits alongside a signed number.
  for(const unit of percent?["%",""]:[""]){
    const room=limit-sign.length-unit.length;
    for(let digits=Math.min(room,15);digits>0;digits--){
      const rounded=magnitude.toPrecision(digits);
      const short=Number(rounded)===magnitude?String(magnitude):rounded;
      if(short.length<=room)return sign+short+unit;
      const exponent=magnitude.toExponential(digits-1).replace("e+","e");
      if(exponent.length<=room)return sign+exponent+unit;
    }
  }
  return sign || "…";
}

// All measurements are in logical pixels. The browser handles physical monitor DPI once.
export function measure(view:View, raw:boolean, compact:boolean, scale:number, points:number, zoom=1) {
  const entry=view.tables[view.active];
  const s=scale;
  const px=(n:number)=>Math.round(n*s);
  const numeric=entry.kind==="2D" || entry.kind==="3D";
  const font=Math.round(points*96/72*zoom);
  const text=(label:string)=>Math.ceil(context.measureText(label).width);
  context.font=12*s+'px "JetBrains Mono",Consolas,monospace';
  const x=measureAxis(view.x,raw,s),y=measureAxis(view.y,raw,s);
  const widths=x.pixels;
  const headers=widths.map(w=>w+5);
  const columns=widths.map(w=>Math.max(px(compact?28:36),w+px(8))),content=headers.map(()=>0);
  // Row headers need two 3px insets, their border and a rounding pixel.
  const side=Math.max(px(21),Math.max(...y.pixels)+Math.max(8,px(8)));
  context.font=12*s+'px "Segoe UI"';
  const category=entry.category?text(entry.category.toUpperCase())+px(30):0;
  context.font=20*s+'px "Segoe UI"';
  const heading=text(view.table)+px(192)+category;
  context.font=font*s+'px "JetBrains Mono",Consolas,monospace';
  // In the numeric font each ASCII digit, sign and decimal point occupies one cell.
  // Measure a single run, keeping the actual font metrics for other labels.
  const advance=context.measureText("0000000000").width/10;
  // Qt rounds each digit's advance. Keep enough space for the browser's
  // fractional glyphs on long values, using at most the left padding.
  const digit=Math.round(advance);
  let min=Infinity,max=-Infinity,minLabel="",maxLabel="";
  view.cells.forEach(cells=>cells.forEach((v,col)=>{
    const value=raw?v.raw??v.real:v.real;
    const shown=label(v,raw,view.step);
    if(value<min){min=value;minLabel=shown;}
    if(value>max){max=value;maxLabel=shown;}
    const digits=/^[+\-0-9.eE]+$/.test(shown);
    const width=digits?advance*shown.length:text(shown);
    content[col]=Math.max(content[col],width);
    const preferred=digits?Math.max(digit*shown.length,Math.ceil(width)-3):width;
    columns[col]=Math.max(columns[col],px(8)+preferred);
  }));
  // Match the 7–24 pt Qt setting, with smaller compact padding and the same minimum density.
  const row=px(Math.max(compact?14:18,Math.round(font*1.31)+(compact?2:12)));
  const head=px(26); // Axis labels use the UI font independently of the value font.
  const frame=px(24);
  const floor=px(compact?30:42);
  let width=Math.max(px(348),heading+frame);
  let height=px(168);
  if(numeric){
    const cells=columns.reduce((a,b)=>a+Math.max(floor,b),side)+(entry.kind==="3D"?px(20):0);
    // Minimum legend, frame chrome, metadata, table commands and axis captions.
    width=Math.max(width,px(618),cells+frame+3);
    // Chrome 44, title 63, commands 38, axis 20, legend 40, and two border pixels.
    height=px(205)+2+head+view.cells.length*row;
  }else if(entry.kind==="Switch"){
    height=Math.max(height,px(144+24*(view.flags??view.choices).length));
  }else{
    width=Math.max(width,px(400)+text(label(view.cells[0][0],raw,view.step))*2);
    height=px(206);
  }
  return {width,height,numeric,columns,headers,content,side,row,head,font:font*s,floor,min,max,
    rows:view.cells.length,axisFont:12*s,advance,
    minLabel,maxLabel,xLabels:x.labels,yLabels:y.labels};
}

export const gridFitLimit=140;

// The frame uses preferred dimensions. Fit only changes the grid inside it, so
// resizing never feeds yesterday's rounded widths back into the next measurement.
export function fitGrid(size:ReturnType<typeof measure>,width:number,height:number,manual?:number,clientWidth=width,clientHeight=height){
  const {font,head,rows,headers,content,axisFont}=size;
  // offsetWidth/Height round fractional CSS pixels up or down. Leave a pixel
  // for rounding so a fitted grid cannot acquire scrollbars at fractional DPI.
  const room=Math.max(0,width-1);
  const space=Math.floor((height-head-1)/rows);
  // A large preferred font must not also enlarge the minimum readable size.
  const minimum=Math.min(60,Math.ceil(900/font));
  const padding=(zoom:number)=>font*zoom<1100?1:3;
  // Keep the 3px edit corner clear even at the smallest zoom.
  const inset=(zoom:number)=>Math.max(3,2*padding(zoom))+1;
  const column=(i:number,zoom:number)=>Math.max(headers[i],Math.ceil(content[i]*zoom/100)+inset(zoom));
  const minimumRow=(zoom:number)=>Math.ceil(Math.max(axisFont,font*zoom/100)*1.2)+1;
  let zoom=manual??100;
  if(manual===undefined && width>0 && height>0){
    const fits=(z:number)=>minimumRow(z)<=space &&
      headers.reduce((sum,_,i)=>sum+column(i,z),size.side)<=room;
    if(fits(gridFitLimit))zoom=gridFitLimit;
    else{
      let high=gridFitLimit;
      zoom=minimum;
      while(high-zoom>1){
        const mid=Math.floor((zoom+high)/2);
        if(fits(mid))zoom=mid;
        else high=mid;
      }
    }
  }
  const columns=headers.map((_,i)=>column(i,zoom));
  const preferred=Math.round(size.row*zoom/100);
  const limited=manual===undefined && width>0 && height>0 &&
    (minimumRow(zoom)>space || columns.reduce((sum,w)=>sum+w,size.side)>room);
  // Test the full viewport first so old scrollbars never prevent Fit. When one
  // axis must scroll, use the remaining client area for the other axis.
  const rowSpace=limited?Math.floor(((clientHeight||height)-head-1)/rows):space;
  const row=Math.max(minimumRow(zoom),manual===undefined && height>0?Math.min(preferred,rowSpace):preferred);
  const available=limited?(clientWidth||width)-1:room;
  const fitted=fitColumns(columns,size.side,size.floor,available);
  const characters=fitted.map(w=>Math.max(1,Math.floor((w-inset(zoom))*100/(size.advance*zoom))));
  const edges=[0];
  for(const w of fitted)edges.push(edges[edges.length-1]+w);
  return {zoom,minimum,limited,padding:padding(zoom),font:font*zoom/100,side:size.side,row,columns:fitted,characters,edges};
}

// Shrink padding before allowing horizontal scrolling. Never stretch short rows across a window.
function fitColumns(columns:number[],side:number,floor:number,available:number){
  const natural=columns.map(n=>Math.max(n,floor));
  const room=available-side-columns.reduce((a,b)=>a+b,0);
  if(room<=0)return columns;
  const spare=columns.map((n,i)=>natural[i]-n);
  const total=spare.reduce((a,b)=>a+b,0);
  if(room>=total)return natural;
  const extra=spare.map(n=>n*room/total);
  const order=extra.map((n,i)=>({i,fraction:n%1})).sort((a,b)=>b.fraction-a.fraction);
  const result=columns.map((n,i)=>n+Math.floor(extra[i]));
  const left=room-extra.reduce((sum,n)=>sum+Math.floor(n),0);
  for(let i=0;i<left;i++)result[order[i].i]++;
  return result;
}

export function studio(w:number,h:number,s:number,size:ReturnType<typeof measure>,slot:number,titleHeight:number):Rect {
  const gap=Math.round(12*s);
  // Let a large numeric grid use the outer gap before introducing a scrollbar.
  // fit() still offsets smaller windows and clamps the larger ones to the board.
  const maxW=Math.max(1,size.numeric?w:w-gap), maxH=Math.max(1,h-gap);
  let {width,height}=size;
  if(size.numeric){
    height+=Math.max(0,titleHeight-Math.round(63*s));
    if(height>maxH) width+=10;
    if(width>maxW) height+=10;
  }
  width=Math.min(width,maxW);
  height=Math.min(height,maxH);
  return size.numeric
    ? {x:gap+Math.round(slot*38*s),y:gap+Math.round(slot*34*s),width,height}
    : {x:slot%2?w-width-gap:gap,y:h-height-gap-Math.round(Math.floor(slot/2)*30*s),width,height};
}

// Retain the requested rectangle separately. A transient clamp must never change the next resize.
export function fit(r:Rect,w:number,h:number) {
  const width=Math.min(w,r.width),height=Math.min(h,r.height);
  return {width,height,x:Math.min(w-width,Math.max(0,r.x)),y:Math.min(h-height,Math.max(0,r.y))};
}

export function arrange(kind:"Tile"|"Cascade",slot:number,count:number,w:number,h:number):Rect{
  if(kind==="Cascade"){
    const d=Math.min(26,Math.floor(Math.min(w,h)/(count+2)));
    return {x:slot*d,y:slot*d,width:w-(count-1)*d,height:h-(count-1)*d};
  }
  const columns=Math.min(count,Math.max(1,Math.round(Math.sqrt(count*w/Math.max(1,h)))));
  const rows=Math.ceil(count/columns),row=Math.floor(slot/columns),col=slot%columns;
  const n=Math.min(columns,count-row*columns);
  const x=Math.floor(w*col/n),y=Math.floor(h*row/rows);
  return {x,y,width:Math.floor(w*(col+1)/n)-x,height:Math.floor(h*(row+1)/rows)-y};
}

// Mirror the Python frame's specific correction for a copied fuel-table description.
export function description(view:View){
  if(view.table.split(" [")[0]==="Ignition Timing - Base" && view.unit==="°BTDC" &&
    view.description.startsWith("This table contains the Injector Pulse Width (in milliseconds)"))
    return "Base ignition timing advance (°BTDC) by load and engine speed.";
  return view.description;
}
