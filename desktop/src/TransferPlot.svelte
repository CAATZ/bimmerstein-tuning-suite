<script lang="ts">
  import {transferVolts} from "./analysis";
  import {scaleLabels} from "./numeric";
  let {values,name,other,requested,limited,label="Reference",at=0,select,volts=transferVolts,otherVolts,unit="kg/hr"}:{
    values:number[];name:string;other?:number[];requested?:number[];limited?:ReadonlyMap<number,unknown>;label?:string;at?:number;select?:(i:number)=>void;volts?:number[];otherVolts?:number[];unit?:string;
  }=$props();
  let hover=$state<number>();
  const all=$derived(values.concat(other??[],requested??[]));
  const high=$derived(Math.max(...all)), low=$derived(Math.min(0,...all));
  let width=$state(0),height=$state(0);
  const reference=$derived(otherVolts?.length===other?.length && otherVolts?otherVolts:volts);
  const left=$derived(Math.min(...volts,...reference)), right=$derived(Math.max(...volts,...reference));
  const x=(i:number,axis=volts)=>8+(axis[i]-left)*(width-16)/(right-left||1);
  const y=(n:number)=>height-8-(n-low)*(height-16)/(high-low||1);
  const points=(v:number[],axis=volts)=>v.map((n,i)=>x(i,axis)+","+y(n)).join(" ");
  const index=$derived(hover??at);
  const limits=$derived(scaleLabels([high,low],7));
  const readings=$derived(scaleLabels([values[index],...(other?[other[index]]:[])],7));
  const fmt=(n:number)=>Number(n.toPrecision(12));
  const flow=(n:number)=>Number(n.toFixed(4));
  function nearest(e:PointerEvent){
    const rect=(e.currentTarget as SVGSVGElement).getBoundingClientRect();
    const px=e.clientX-rect.left;
    let best=0;
    for(let i=1;i<values.length;i++)if(Math.abs(x(i)-px)<Math.abs(x(best)-px))best=i;
    return best;
  }
</script>

<figure aria-label="Transfer curves">
  <figcaption class="copyable">
    <strong title={String(values[index])}>{name} · {requested?flow(values[index]):readings[0]} {unit}</strong>
    {#if requested}<span class="calculated" title={String(requested[index])}>Calculated · {flow(requested[index])} {unit}</span>{/if}
    {#if other}<span class:reference={!!requested} title={String(other[index])}>{label} · {requested?flow(other[index]):readings[1]} {unit}{#if reference[index]===volts[index]} · Δ {requested?flow(values[index]-other[index]):fmt(values[index]-other[index])}{:else} at {fmt(reference[index])} V{/if}</span>{/if}
  </figcaption>
  <div class="ticks"><span>{limits[0]}</span><span>{high===low?"":limits[1]}</span></div>
  <svg bind:clientWidth={width} bind:clientHeight={height} role="img" aria-label="Flow versus voltage"
    onpointermove={e=>hover=nearest(e)} onpointerleave={()=>hover=undefined} onpointerdown={e=>{if(e.button===0)select?.(nearest(e));}}>
    {#each [0,.25,.5,.75,1] as f}
      <path d={"M8 "+(8+(height-16)*f)+"H"+(width-8)+" M"+(8+(width-16)*f)+" 8V"+(height-8)} stroke="var(--line)" opacity=".7"/>
    {/each}
    <path d={volts.map((_,i)=>"M"+x(i)+" "+(height-6)+"v5").join("")} stroke="var(--dim)" opacity=".65"/>
    {#if requested}
      {#each requested as _,i}
        {#if limited?.has(i)}
          <rect x={i?(x(i-1)+x(i))/2:x(i)} y="8" width={((i===values.length-1?x(i):x(i+1))-(i?x(i-1):x(i)))/2} height={Math.max(0,height-16)} shape-rendering="crispEdges" fill="var(--warn)" opacity=".14"/>
        {/if}
      {/each}
      <polyline class="requested" points={points(requested)} fill="none" stroke="var(--warn)" stroke-width="2" stroke-dasharray="5 4"/>
    {/if}
    <polyline points={points(values)} fill="none" stroke="var(--chart)" stroke-width="2"/>
    {#if other}<polyline points={points(other,reference)} fill="none" stroke={requested?"var(--dim)":"var(--warn)"} stroke-width="1.75" stroke-dasharray={requested?"2 4":"5 4"}/>{/if}
    <line x1={x(index)} x2={x(index)} y1="0" y2={height} stroke="var(--dim)"/>
    <circle cx={x(index)} cy={y(values[index])} r="4" fill="var(--accent)" stroke="var(--text)"/>
  </svg>
  <div class="axis copyable"><span>{fmt(left)} V</span><span>{fmt(right)} V</span></div>
  {#if select}
    <label class="sample">
      <span class="copyable">Point {index+1} · {fmt(volts[index])} V</span>
      <input type="range" min="1" max={values.length} value={at+1} aria-label="Transfer sample"
        aria-valuetext={`${at+1} of ${values.length}, ${fmt(volts[at])} V, ${fmt(values[at])} ${unit}`}
        onfocus={()=>hover=undefined} oninput={e=>{hover=undefined;select?.(e.currentTarget.valueAsNumber-1);}}/>
    </label>
  {/if}
</figure>

<style>
  figure{margin:0;display:grid;grid-template-columns:auto minmax(0,1fr);grid-template-rows:auto minmax(3em,1fr) auto;
    gap:var(--space-1);min-width:0;min-height:0;flex:1;overflow:auto;scrollbar-width:thin;padding:var(--space-2);
    background:var(--bg);font:.94em var(--mono);font-variant-numeric:tabular-nums}
  figcaption,.axis,.ticks{display:flex;justify-content:space-between;color:var(--dim)}
  figcaption{grid-column:span 2;gap:var(--space-3);white-space:nowrap;overflow:auto;scrollbar-width:thin;color:var(--warn)}
  strong{color:var(--chart)}
  figcaption:has(.calculated){flex-wrap:wrap;gap:4px 10px}
  .reference{color:var(--dim)}
  .calculated:before{content:"";display:inline-block;border-top:2px dashed currentColor;width:1.5em;margin:0 .5em .25em 0}
  .axis{grid-column:2;gap:var(--space-2);white-space:nowrap;overflow:auto;scrollbar-width:thin}
  .sample{grid-column:1/-1;display:flex;gap:var(--space-2);align-items:center;margin:0;white-space:nowrap;color:var(--text)}
  .sample span{min-width:19ch}
  .sample input{flex:1;min-width:4em;min-height:var(--control-sm);margin:0}
  .ticks{flex-direction:column;text-align:right}
  svg{width:100%;height:100%;min-width:0;min-height:0;cursor:crosshair}
</style>
