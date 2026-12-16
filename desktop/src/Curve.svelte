<script lang="ts">
  import type {Position,View} from "./document";
  import {axisLabels,label} from "./workspace";
  import {scaleLabels} from "./numeric";
  import ChartTools from "./ChartTools.svelte";
  import {dragValue,series,type ReferenceLayer,type ChartSource,type EditPoint} from "./chart";
  let {view,position,onselect,onedit,source,layer=$bindable("Values")}:{
    view:View;position:Position;onselect:(p:Position)=>void;source?:ChartSource;onedit?:EditPoint;layer?:ReferenceLayer;
  }=$props();
  let editing=$state(false);
  let width=$state(0),height=$state(0);
  let over=$state<number>();
  let drag=$state<{id:number;y:number;col:number;value:number}>();
  const data=$derived(series(view.cells,layer,source));
  const x=$derived(view.x.map(v=>v.real));
  const labels=$derived(axisLabels(view.x,false));
  const y=$derived(data.cells[0].map(v=>v.real));
  const values=$derived(data.reference?y.concat(data.reference[0].map(v=>v.real)):y);
  const start=$derived(Math.min(...x)),end=$derived(Math.max(...x));
  const low=$derived(Math.min(...values)),high=$derived(Math.max(...values));
  const col=$derived(drag?.col??over??position.col);
  const px=(value:number)=>8+Math.max(0,width-16)*(end===start?.5:(value-start)/(end-start));
  const py=(value:number)=>8+Math.max(0,height-16)*(high===low?.5:(high-value)/(high-low));
  const points=$derived(x.map((v,i)=>({x:px(v),y:py(y[i])})));
  const trace=$derived(points.map(p=>p.x+","+p.y).join(" "));
  const cursor=$derived(col==null?null:points[col]);
  const levels=$derived(scaleLabels([high,(high+low)/2,low],6));
  function nearest(e:PointerEvent){
    const rect=(e.currentTarget as SVGSVGElement).getBoundingClientRect();
    const at=e.clientX-rect.left,level=e.clientY-rect.top;
    return points.reduce((best,p,i)=>{
      const dx=Math.abs(p.x-at)-Math.abs(points[best].x-at);
      if(dx===0)return Math.abs(p.y-level)<Math.abs(points[best].y-level)?i:best;
      return dx<0?i:best;
    },0);
  }
  function down(e:PointerEvent & {currentTarget:SVGSVGElement}){
    if(e.button!==0)return;
    const i=nearest(e);
    if(!editing||!onedit||!view.cells[0][i].editable){onselect({row:0,col:i});return;}
    e.currentTarget.setPointerCapture(e.pointerId);
    drag={id:e.pointerId,col:i,y:e.clientY,value:y[i]};
  }
  function move(e:PointerEvent){
    if(drag?.id===e.pointerId){
      drag.value=dragValue(view,{row:0,col:drag.col},e.clientY-drag.y,high-low,height-16);
    }else over=nearest(e);
  }
  function up(e:PointerEvent){
    if(!drag||drag.id!==e.pointerId)return;
    move(e);
    const {col,value}=drag;
    drag=undefined;
    if(value!==y[col])onedit?.({row:0,col},value);
    else onselect({row:0,col});
  }
  function cancel(e:KeyboardEvent){
    if(e.key==="Escape" && drag){drag=undefined;e.preventDefault();}
  }
</script>

<svelte:window onkeydown={cancel}/>
<figure>
  <figcaption>
    <strong class="copyable">
      {#if col!=null && cursor}
        {labels[col]} {view.x_unit} · {data.delta?"Δ ":""}{drag?.value??(data.delta?data.cells[0][col].text:label(data.cells[0][col],false,view.step))} {view.unit}
        {#if data.reference}<small> vs {label(data.reference[0][col],false,view.step)}</small>{/if}
      {:else}Select a point{/if}
    </strong>
    {#if onedit||source}
      <div class="curve-tools"><ChartTools bind:layer bind:editing {source} editable={!!onedit}/></div>
    {/if}
  </figcaption>
  <div class="ticks">
    <span>{levels[0]}</span>
    {#if high!==low}
      {#if height>95}<span>{levels[1]}</span>{/if}
      <span>{levels[2]}</span>
    {/if}
  </div>
  <svg bind:clientWidth={width} bind:clientHeight={height} role="img" aria-label={view.table}
    class:editing onpointerdown={down} onpointermove={move} onpointerup={up}
    onlostpointercapture={()=>drag=undefined} onpointerleave={()=>over=undefined}>
    {#each [0,.25,.5,.75,1] as fraction}
      {@const line=8+fraction*(height-16)}
      <line x1="8" y1={line} x2={width-8} y2={line} stroke="var(--line)" opacity=".65"/>
      <line x1={8+(width-16)*fraction} x2={8+(width-16)*fraction} y1="8" y2={height-8} stroke="var(--line)" stroke-dasharray="3 4"/>
    {/each}
    {#if low<0 && high>0}<line x1="8" x2={width-8} y1={py(0)} y2={py(0)} stroke="var(--dim)"/>{/if}
    <path d={points.map(p=>"M"+p.x+" "+(height-6)+"v5").join("")} stroke="var(--dim)" opacity=".75"/>
    <polygon points={"8,"+(height-8)+" "+trace+" "+(width-8)+","+(height-8)} fill="var(--chart)" opacity=".075"/>
    <polyline points={trace} fill="none" stroke="var(--chart)" stroke-linejoin="round" stroke-width="2.2"/>
    {#if data.reference}
      <polyline class="baseline" points={data.reference[0].map((v,i)=>px(x[i])+","+py(v.real)).join(" ")}
        stroke="var(--warn)" fill="none" stroke-dasharray="6 4" stroke-width="1.8"/>
    {/if}
    {#if cursor}
      {@const cy=drag?py(drag.value):cursor.y}
      <path d={"M"+cursor.x+" 0V"+height+" M0 "+cy+"H"+width} stroke="var(--dim)" stroke-dasharray="4 3"/>
      <circle cx={cursor.x} {cy} r="5" stroke="var(--text)" stroke-width="1.5" fill="var(--accent)"/>
    {/if}
  </svg>
  <div class="axis">
    <span>{labels[x.indexOf(start)]}</span><span class="caption" title={view.x_label}>{view.x_label}</span>
    {#if start!==end}<span>{labels[x.indexOf(end)]}</span>{/if}
  </div>
</figure>
<style>
  figure{display:grid;grid-template-columns:auto minmax(0,1fr);grid-template-rows:auto minmax(2em,1fr) auto;
    flex:1;min-height:0;min-width:0;margin:0;padding:var(--space-1);gap:var(--space-1);background:var(--bg);
    font:1em var(--mono);font-variant-numeric:tabular-nums;color:var(--dim);overflow:auto;scrollbar-width:thin}
  figcaption{grid-column:1/-1;display:flex;align-items:center;gap:var(--space-2);overflow:auto;white-space:nowrap;scrollbar-width:thin;font-family:var(--ui)}
  strong{margin-right:auto;min-width:0;overflow:auto;scrollbar-width:thin;font-family:var(--mono);font-weight:400;color:var(--text)}
  .curve-tools{display:flex;gap:var(--space-1);flex:none;align-items:center}
  @container (width < 38em) {
    .curve-tools :global(.point-edit) {width:var(--control-sm);padding:0}
    .curve-tools :global(.point-edit span) {display:none}
    .curve-tools :global(.chart-picker){max-width:10em}
  }
  small{color:var(--warn)}
  svg{width:100%;height:100%;min-width:0;min-height:0;cursor:crosshair;touch-action:none}
  svg.editing{cursor:ns-resize}
  .ticks,.axis{display:flex;justify-content:space-between}
  .ticks{flex-direction:column;text-align:right}
  .ticks:has(:only-child){justify-content:center}
  .axis{grid-column:2;gap:var(--space-2);text-align:center;white-space:nowrap;overflow:auto;scrollbar-width:thin}
  .axis .caption{min-width:0;overflow:hidden;text-overflow:ellipsis;font-family:var(--ui)}
</style>
