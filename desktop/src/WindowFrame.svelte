<script lang="ts">
  import type { Snippet } from "svelte";
  import DocumentTitle from "./DocumentTitle.svelte";
  import { fit, minimizedHeight, type Placement, type Rect } from "./workspace";
  let {pane,swap,initial,override,expanded=false,restore,place=$bindable(),width,height,scale,layer,slot,active,dirty=false,title,icon,chart=false,testid,raise,close,minimize,children}:{
    pane:number;swap?:(pane:number,x:number,y:number)=>void;initial:Rect; override?:Rect; expanded?:boolean; restore?:()=>void; place:Placement; width:number; height:number; scale:number; layer:number; slot:number;
    active:boolean; dirty?:boolean; title:string; icon:string; chart?:boolean; testid:string; raise:()=>void|boolean|Promise<void|boolean>; close:()=>void;
    minimize:()=>void; children:Snippet;
  }=$props();
  const mini=$derived(place.mode==="minimized");
  const full=$derived(expanded || place.mode==="maximized");
  const box=$derived.by(()=>{
    if(full)return {x:0,y:0,width,height};
    const w=Math.min(width,Math.round(216*scale)),h=minimizedHeight(scale);
    const n=Math.max(1,Math.floor(width/Math.max(1,w)));
    if(mini)return fit({x:w*(slot%n),y:height-h*(1+Math.floor(slot/n)),width:w,height:h},width,height);
    return fit(override ?? place.preferred ?? initial,width,height);
  });

  // Keep all windows identifiable when a pane cannot show a full grid row.
  const overview=$derived(!!swap && !mini && !full && (box.width<width || box.height<height) && (box.width<145*scale || box.height<88*scale));
  async function toggle(){
    if(expanded){restore?.();return;}
    const maximize=place.mode==="normal";
    if(await raise()===false)return;
    place.mode=maximize?"maximized":"normal";
  }
  function drag(e:PointerEvent,edge=""){
    if(e.button!==0 || (e.target as Element).closest("button"))return;
    e.preventDefault();
    if(mini)return;
    raise();
    if(full)return;
    const handle=e.currentTarget as HTMLElement;
    const start=box;
    handle.setPointerCapture(e.pointerId);
    if(swap){
      handle.onpointerup=event=>{
        if(Math.hypot(event.clientX-e.clientX,event.clientY-e.clientY)>5)swap?.(pane,event.clientX,event.clientY);
      };
      handle.onlostpointercapture=()=>{handle.onpointerup=null;};
      return;
    }
    handle.onpointermove=event=>{
      const dx=Math.round(event.clientX-e.clientX),dy=Math.round(event.clientY-e.clientY);
      if(!edge){
        place.preferred=fit({...start,x:start.x+dx,y:start.y+dy},width,height);
        return;
      }
      let {x,y}=start,right=x+start.width,bottom=y+start.height;
      const mw=Math.min(width,Math.round(240*scale)),mh=Math.min(height,Math.round(130*scale));
      if(edge.includes("w"))x=Math.max(0,Math.min(right-mw,x+dx));
      if(edge.includes("n"))y=Math.max(0,Math.min(bottom-mh,y+dy));
      if(edge.includes("e"))right=Math.min(width,Math.max(x+mw,right+dx));
      if(edge.includes("s"))bottom=Math.min(height,Math.max(y+mh,bottom+dy));
      place.preferred={x,y,width:right-x,height:bottom-y};
    };
    handle.onlostpointercapture=()=>{handle.onpointermove=null;};
  }
</script>

<article class="frame" data-pane={pane} class:active class:mini class:full class:arranged={!!swap} class:plot-frame={chart} data-testid={testid} aria-label={title}
  style:left={box.x+"px"} style:top={box.y+"px"} style:z-index={layer}
  style:width={full?"100%":box.width+"px"} style:height={full?"100%":box.height+"px"}>
  {#if overview}
    <button class="overview" aria-label="Maximize" {title} onclick={toggle}>
      <i style:--icon={"url('/icons/"+icon+".svg')"}></i>
      <span>{title.split(" — ")[0]}</span>
      <small>{dirty?"● ":""}{title.split(" — ").at(-1)}</small>
    </button>
  {/if}
  <div class="caption" hidden={overview} role="presentation" onpointerdown={e=>drag(e)}
    ondblclick={e=>{if(!(e.target as Element).closest("button"))toggle();}}>
    <i style:--icon={"url('/icons/"+icon+".svg')"}></i>
    {#if dirty}<span class="unsaved" aria-label="Unsaved">●</span>{/if}
    <DocumentTitle text={title} {scale}/>
    {#if !mini}<button aria-label="Minimize" title="Minimize" onclick={minimize}>─</button>{/if}
    <button aria-label={full||mini?"Restore":"Maximize"} title={full||mini?"Restore":"Maximize"} onclick={toggle}>{full||mini?"❐":"□"}</button>
    <button aria-label="Close" title="Close" onclick={close}>×</button>
  </div>
  <div class="body" hidden={mini || overview} onpointerdown={e=>{if(chart || !(e.target as Element).closest("button,td,th,select,input"))raise();}} role="presentation">
    {@render children()}
  </div>
  {#if !mini && !full && !swap}
    {#each ["n","ne","e","se","s","sw","w","nw"] as edge}
      <div role="presentation" data-edge={edge} style:cursor={edge+"-resize"} onpointerdown={e=>drag(e,edge)}></div>
    {/each}
  {/if}
</article>

<style>
  article {container-type:size;position:absolute; border:1px solid var(--line); background:var(--panel); display:flex;
    flex-direction:column; min-width:0; overflow:hidden; border-radius:4px 4px 2px 2px}
  article.active {border-color:var(--input-line)}
  .caption {padding-left:var(--space-2);height:max(var(--control-sm),1.83em);flex:none;display:flex;align-items:center;
    color:var(--dim);background:var(--panel);user-select:none;touch-action:none;cursor:default}
  .caption[hidden]{display:none}
  .overview{display:grid;grid-template-columns:auto minmax(0,1fr);gap:.15em .4em;align-content:center;
    text-align:left;height:100%;padding:.28em .5em;background:transparent;border:0}
  .overview i{width:1.05em;height:1.05em;color:var(--chart)}
  .overview span,.overview small{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .overview small{grid-column:1/-1;color:var(--dim);direction:rtl;text-align:left}
  .active .overview,.overview:hover,.active .caption{background:var(--bar);color:var(--text);box-shadow:inset 3px 0 var(--accent)}
  @container (height < 3em){.overview small{display:none}}
  .arranged:not(.full) .caption{cursor:grab}
  .arranged:not(.full) .caption:active{cursor:grabbing}
  article.full {z-index:2147483600!important}
  .arranged.mini {z-index:2147483601!important}
  @container (width < 14em){.caption i{display:none}}
  .caption i {color:var(--dim)}
  .caption .unsaved {color:var(--warn);margin-left:var(--space-1);font-size:.8em}
  .caption :global(.doc-title) {flex:1;margin-inline:var(--space-2)}
  .caption button {padding:0;width:var(--control-sm);height:100%;border:0;border-radius:0;background:transparent;flex:none;font-size:1.1em}
  .caption button:hover {background:var(--hover)}
  .caption button:last-child:hover {background:var(--primary);color:var(--on-primary)}
  .body:not([hidden]) {flex:1;min-width:0;min-height:0;margin:var(--space-1) var(--space-2) var(--space-2);display:flex;flex-direction:column;overflow:auto;scrollbar-width:thin}
  .arranged .body:not([hidden]){margin:var(--space-1)}
  @container (height < 17em) {
    .frame .body:not([hidden]) {margin:0 var(--space-1) var(--space-1)}
  }
  /* Keep all resize grips outside the interactive canvas. */
  .plot-frame:not(.arranged,.full) .body:not([hidden]) {margin:0 var(--space-2) var(--space-2)}
  [data-edge] {position:absolute; touch-action:none}
  [data-edge*="n"] {top:0;height:4px}
  [data-edge*="s"] {bottom:0;height:6px}
  [data-edge*="w"] {left:0;width:5px}
  [data-edge*="e"] {right:0;width:5px}
  [data-edge="n"],[data-edge="s"] {left:7px;right:7px}
  [data-edge="n"] {right:calc(3 * var(--control-sm))}
  [data-edge="ne"] {width:var(--space-1)}
  [data-edge="e"],[data-edge="w"] {top:var(--control-sm);bottom:7px}
  [data-edge="se"],[data-edge="sw"] {width:var(--space-2);height:var(--space-2)}
</style>
