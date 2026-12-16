export const palettes = {
  "Classic Rainbow":["#30123b","#4145ab","#4675ed","#39a2fc","#1bcfd4","#24eca6","#61fc6c","#a4fc3b","#d1e834","#f3c63a","#fe9b2d","#f36315","#d93806","#b11901","#7a0402"],
  "BimmerStein":["#14263b","#285176","#448da4","#9bc4cb","#d8d8cd","#edb893","#d1715f","#a8383e","#651e31"],
  "Viridis":["#440154","#482878","#3e4a89","#31688e","#26828e","#1f9e89","#35b779","#6ece58","#b5de2b","#fde725"],
  "Inferno":["#000004","#1b0c41","#4a0c6b","#781c6d","#a52c60","#cf4446","#ed6925","#fb9b06","#f7d13d","#fcffa4"],
  "Cividis":["#00224e","#123570","#3b496c","#575d6d","#707173","#8a8678","#a59c74","#c3b369","#e1cc55","#fee838"]
};
export type Palette = keyof typeof palettes;
export const paletteNames=Object.keys(palettes) as Palette[];
export const paletteLabel=(name:Palette)=>name==="Viridis"?"Viridis (perceptual)":name;

export type Appearance = {appearance:string;compact:boolean;fontSize:number;uiSize:number;palette:Palette};
export function setTheme({appearance,uiSize}:Pick<Appearance,"appearance"|"uiSize">){
  const root=document.documentElement;
  root.classList.toggle("light",appearance==="Light" || (appearance==="System" && matchMedia("(prefers-color-scheme:light)").matches));
  root.classList.toggle("contrast",appearance==="High contrast");
  root.style.fontSize=uiSize*.875+"%";
}

// Standalone SVG and PNG exports need concrete colors even outside the application.
export function graphTheme(){
  const root=document.documentElement,style=getComputedStyle(root);
  const tone=(name:string)=>style.getPropertyValue("--"+name).trim().replace(/^#(.)(.)(.)$/,"#$1$1$2$2$3$3");
  return {light:root.classList.contains("light"),bg:tone("bg"),bar:tone("bar"),line:tone("line"),
    text:tone("text"),dim:tone("dim"),cursor:tone("chart"),warning:tone("warn"),focus:tone("focus")};
}

export function dockSizes(w:number,h:number,scale:number,tree:number,info:number,showTree:boolean,showInfo:boolean){
  const left=showTree?tree*scale:0,right=showInfo?info*scale:0;
  // Prioritize the preferred dock ratio, leaving a usable center even just
  // before the switch to overlays. Never feed the fitted size back as input.
  // Leave space for a 20-column map and its row labels on laptop displays.
  const center=scale*Math.max(760,Math.min(840,980-h/scale*.2));
  // With two docks, reserve room for a folded grid before giving the sides
  // more than 320 logical pixels. Keep the same proportions on tiny screens.
  const both=showTree && showInfo;
  const sides=both?Math.min(w*.4,Math.max(320*scale,w-680*scale)):w*.23;
  const max=Math.min(w*(both?.54:.34),Math.max(sides,w-center));
  const ratio=Math.min(1,max/Math.max(1,left+right));
  return [Math.round(left*ratio),Math.round(right*ratio)];
}

const linear=Array.from({length:256},(_,i)=>i/255<=.04045?i/255/12.92:((i/255+.055)/1.055)**2.4);
function palette(colors:string[]){
  const rgb=colors.map(color=>[1,3,5].map(i=>parseInt(color.slice(i,i+2),16)));
  return Array.from({length:256},(_,level)=>{
    const position=level/255*(rgb.length-1);
    const i=Math.min(Math.floor(position),rgb.length-2);
    const [r,g,b]=rgb[i].map((v,j)=>Math.round(v+(rgb[i+1][j]-v)*(position-i)));
    const y=.2126*linear[r]+.7152*linear[g]+.0722*linear[b];
    const ink=y>.179?"#000000":"#ffffff";
    return `--fill: rgb(${r} ${g} ${b}); --ink: ${ink}`;
  });
}
const colors=Object.fromEntries(paletteNames.map(name=>[name,palette(palettes[name])]));
const diverging=[["#5c9ded","#3a3f46","#ff6b6b"],["#2f6fce","#d2d5da","#d84343"]]
  .map(stops=>({stops,colors:palette(stops)}));
export function differenceScale(light:boolean, extent:number){
  const {stops,colors}=diverging[Number(light)];
  return {stops,style:(delta:number)=>{
    const ratio=delta===0?0:Number.isFinite(delta)&&extent>0?delta/extent:Math.sign(delta);
    return colors[Math.round(127.5*(1+Math.min(1,Math.max(-1,ratio))))];
  }};
}
export function heat(real:number,min:number,max:number,name:Palette="Classic Rainbow"){
  const ratio=max===min?0:(real-min)/(max-min);
  return colors[name][Math.max(0,Math.min(255,Math.floor(ratio*255)))];
}
