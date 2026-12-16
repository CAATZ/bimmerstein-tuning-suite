import type {Rect} from "./workspace";

export const layoutNames=["Automatic","Focus","Side by side","Stacked","Four panels","Main + two","Two + one",
  "Table + graph","Compare pair","Compare three","Cascade","Studio"] as const;
// Keep the original preference key for existing profiles.
export const layoutLabel=(name:string)=>name==="Studio"?"Freeform":
  name==="Compare pair"?"Two columns":name==="Compare three"?"Three columns":name;
export type Layout=typeof layoutNames[number];
export type PanelKind="grid"|"graph"|"compact";
export type Ratios=Record<string,number>;
export type SavedPane={name:string;kind:string;chart:boolean;bounds?:Rect;zoom:number;fit?:boolean;raw:boolean;rom:number};
export type SavedLayout={name:string;layout:Layout;ratios:Ratios;panes:SavedPane[]};
export type Divider=Rect & {axis:"x"|"y";key:string;fraction:number};
type Arrangement={rects:Rect[];dividers:Divider[]};

function autoColumns(count:number,w:number,h:number){
  // Favor wide grids. Break ties by keeping fewer rows and avoid a very
  // short final row when another arrangement fits as well.
  let best=1,score=Infinity;
  for(let cols=1;cols<=count;cols++){
    const rows=Math.ceil(count/cols);
    const cost=Math.abs(Math.log((w/cols)/(h/rows)/1.45))+.5*(rows*cols-count)/count;
    if(cost<=score){best=cols;score=cost;}
  }
  return best;
}

export function arranged(layout:Layout,kinds:PanelKind[],width:number,height:number,scale:number,ratios:Ratios):Arrangement {
  const n=kinds.length;
  const rects:Rect[]=[],dividers:Divider[]=[];
  if(!n || width<1 || height<1 || layout==="Studio")return {rects,dividers};
  if(layout==="Focus")return {rects:[{x:0,y:0,width,height}],dividers};
  if(layout==="Cascade"){
    const step=Math.min(Math.round(28*scale),Math.floor(Math.min(width,height)/(n+2)));
    return {rects:kinds.map((_,i)=>({x:i*step,y:i*step,width:width-(n-1)*step,height:height-(n-1)*step})),dividers};
  }
  const gap=Math.max(1,Math.min(Math.round(5*scale),Math.floor(Math.min(height,width)/(n*3))));
  // Each row of the same length shares its dividers. Only normalized requested
  // positions are saved, so a temporary minimum size never changes a layout.
  function bands(axis:"x"|"y",count:number,cross=0,extent=axis==="x"?height:width,first=1/count){
    const size=axis==="x"?width:height;
    const min=Math.min(Math.round((axis==="x"?202:115)*scale),Math.floor(size/count*.7));
    let start=0;
    return Array.from({length:count},(_,i)=>{
      const previous=start+(i?Math.floor(gap/2):0);
      if(i===count-1)return [previous,Math.max(1,size-previous)];
      const key=axis+count+"-"+(i+1);
      const fraction=ratios[key]??(count===2?first:(i+1)/count);
      start=Math.max(start+min,Math.min(size-min*(count-i-1),Math.round(size*fraction)));
      const at=start-Math.ceil(gap/2);
      const current=dividers.find(d=>d.key===key);
      if(current){
        if(axis==="x")current.height=cross+extent-current.y;
        else current.width=cross+extent-current.x;
      }else{
        dividers.push({key,axis,fraction:start/size,...(axis==="x"?
          {x:at,y:cross,width:gap,height:extent}:{y:at,x:cross,height:gap,width:extent})});
      }
      return [previous,Math.max(1,at-previous)];
    });
  }

  const portrait=height>width*.98;
  if(n>4 && (layout==="Main + two" || layout==="Two + one"))return arranged("Automatic",kinds,width,height,scale,ratios);
  if(n>=3 && layout==="Main + two"){
    const [[x,w],[x2,w2]]=bands("x",2,0,height,.61);
    rects.push({x,y:0,width:w,height});
    for(const [y,h] of bands("y",n-1,x2,w2))rects.push({x:x2,y,width:w2,height:h});
    return {rects,dividers};
  }
  if(n>=3 && layout==="Two + one"){
    const [[y,h],[y2,h2]]=bands("y",2,0,width,.58);
    for(const [x,w] of bands("x",n-1,y,h))rects.push({x,y,width:w,height:h});
    rects.push({x:0,y:y2,width,height:h2});
    return {rects,dividers};
  }
  let cols=autoColumns(n,width,height);
  if(layout==="Side by side" || layout==="Compare pair" || layout==="Four panels")cols=2;
  if(layout==="Stacked")cols=n>4?Math.ceil(n/3):1;
  if(layout==="Compare three")cols=3;
  if(layout==="Table + graph")cols=portrait?1:2;
  if(layout==="Automatic" && n===2)cols=portrait?1:2;
  if(layout==="Automatic" && n===3 && kinds.filter(x=>x==="compact").length===2 && kinds[0]!=="compact")
    return arranged(portrait?"Two + one":"Main + two",kinds,width,height,scale,ratios);
  const rows=Math.ceil(n/cols);
  const fraction=layout==="Automatic" && n===2 && kinds[0]!==kinds[1]
    ? kinds[0]==="compact"?.35:kinds[1]==="compact"?.65:.5
    : layout==="Table + graph"?.55:.5;
  const spans=bands("y",rows,0,width,fraction);
  for(const [row,[y,h]] of spans.entries()){
    for(const [x,w] of bands("x",Math.min(cols,n-row*cols),y,h,fraction))rects.push({x,y,width:w,height:h});
  }
  return {rects,dividers};
}
