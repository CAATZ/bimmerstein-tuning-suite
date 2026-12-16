<script lang="ts">
  import {differences,indexByRpm,line,rpmTicks,type Run} from "./dyno";
  import {differenceLabel,scaleLabels} from "./numeric";
  let {run,reference,label}: {run:Run;reference?:Run;label:string}=$props();
  let delta=$state(false), cursor=$state.raw<{index:number;rpm:number}>();
  const metric=$derived(run.units==="Metric");
  const power=$derived(metric?"kW":"hp"),torque=$derived(metric?"N·m":"lb·ft");
  const {difference,sourceRows}=$derived.by(()=>{
    const sourceRows:number[]=[];
    const difference=reference && differences(run.points,reference.points,sourceRows);
    return {difference,sourceRows};
  });
  const showingDelta=$derived(!!(delta&&difference?.length));
  const points=$derived(showingDelta?difference!:run.points);
  const overlay=$derived(showingDelta?undefined:reference);
  const graph=$derived.by(()=>{
    let left=Infinity,right=-Infinity,bottom=0,top=0;
    for(const series of [points,overlay?.points??[]]){
      for(const [r,p,t] of series){
        left=Math.min(left,r);right=Math.max(right,r);
        bottom=Math.min(bottom,p,t);top=Math.max(top,p,t);
      }
    }
    const extra=(top-bottom||1)*.06;
    top+=extra;
    if(bottom<0||showingDelta)bottom-=extra;
    const x=(v:number)=>right===left?375:60+630*(v-left)/(right-left);
    const y=(v:number)=>226-207*(v-bottom)/(top-bottom);
    const paths=(series:typeof points)=>[line(series,1,x,y),line(series,2,x,y)];
    return {left,right,bottom,top,x,y,paths:paths(points),reference:overlay?paths(overlay.points):[]};
  });
  const ticks=$derived(rpmTicks(graph.left,graph.right));
  const speeds=$derived(scaleLabels(ticks,6));
  const levels=$derived([0,.25,.5,.75,1].map(t=>graph.bottom+t*(graph.top-graph.bottom)));
  const values=$derived(scaleLabels(levels,4));
  const extraLeft=$derived(Math.max(0,...values.map(s=>s.length*9-50)));
  const extraRight=$derived(Math.max(0,speeds.at(-1)!.length*4.5-32));
  // Store the original run row in both views. Different rows can share an RPM.
  const index=$derived.by(()=>{
    const row=cursor?.index??Math.floor(run.points.length/2);
    const rpm=cursor?.rpm??run.points[row][0];
    const i=showingDelta?sourceRows.indexOf(row):row;
    return points[i]?.[0]===rpm?i:indexByRpm(points,rpm);
  });
  const point=$derived(points[index]);
  function select(i:number){cursor={index:showingDelta?sourceRows[i]:i,rpm:points[i][0]};}
  function move(event:PointerEvent){
    const chart=event.currentTarget as SVGSVGElement;
    const matrix=chart.getScreenCTM();
    if(!matrix)return;
    const local=new DOMPoint(event.clientX,event.clientY).matrixTransform(matrix.inverse());
    select(indexByRpm(points,graph.left+(local.x-60)/630*(graph.right-graph.left)));
  }
  const fmt=(value:number)=>Number(value.toPrecision(4));
</script>

<section>
  <div class="peaks copyable" data-testid="dyno-result">
    {#if showingDelta}<span>Run peaks · chart shows run minus reference</span>{/if}
    <strong>Power · {differenceLabel(run.max_power[0],1)} {power} at {Number(run.max_power[1].toPrecision(12))} rpm</strong>
    <strong>Torque · {differenceLabel(run.max_torque[0],1)} {torque} at {Number(run.max_torque[1].toPrecision(12))} rpm</strong>
  </div>
  {#if reference}
    <div class="row">
      <div class="segments" role="group" aria-label="Reference display">
        <button aria-pressed={!showingDelta} onclick={()=>delta=false}>Overlay</button>
        <button aria-pressed={showingDelta} disabled={!difference?.length} onclick={()=>delta=true}>Difference</button>
      </div>
      <span>{showingDelta?"Current − reference":"Dashed reference"} · {label}</span>
    </div>
    {#if !difference?.length}
      <p>{difference?"No shared RPM range.":"The reference needs a single rising or falling RPM sweep for a difference curve."}</p>
    {/if}
  {/if}
  <svg viewBox={[-extraLeft,0,724+extraLeft+extraRight,264].join(" ")} role="img" aria-label={showingDelta?"Power and torque differences at shared RPM":"Estimated wheel power and torque over engine speed"} onpointermove={move}>
    {#each levels as v,i}
      <line x1="60" x2="690" y1={graph.y(v)} y2={graph.y(v)}/>
      <text text-anchor="end" x="54" y={graph.y(v)+5}>{values[i]}</text>
    {/each}
    {#each ticks as r,i}
      <line x1={graph.x(r)} x2={graph.x(r)} y1="19" y2="226"/>
      <text class="rpm-tick" text-anchor="middle" x={graph.x(r)} y="249">{speeds[i]}</text>
    {/each}
    <line x1="60" x2="690" y1={graph.y(0)} y2={graph.y(0)} class="zero"/>
    {#each graph.paths as path,i}
      {@const peak=i===0?run.max_power:run.max_torque}
      <g class:torque={i===1}>
        <polyline points={path}/>
        {#if overlay}<polyline stroke-dasharray="7 6" points={graph.reference[i]}/>{/if}
        {#if i===0}
          {#if !showingDelta}
            <circle cx={graph.x(peak[1])} cy={graph.y(peak[0])} r="5"><title>Peak · {fmt(peak[0])} {power}</title></circle>
          {/if}
          <circle class="active" cx={graph.x(point[0])} cy={graph.y(point[1])} r="4"/>
        {:else}
          {#if !showingDelta}
            <rect x={graph.x(peak[1])-5} y={graph.y(peak[0])-5} width="10" height="10"><title>Peak · {fmt(peak[0])} {torque}</title></rect>
          {/if}
          <rect class="active" x={graph.x(point[0])-4} y={graph.y(point[2])-4} width="8" height="8"/>
        {/if}
      </g>
    {/each}
    <line class="zero" x1={graph.x(point[0])} x2={graph.x(point[0])} y1="16" y2="230" stroke-dasharray="3 3"/>
  </svg>
  <div class="row cursor">
    <b>{Number(point[0].toPrecision(12))} rpm</b>
    <input type="range" aria-label="Dyno cursor" aria-valuetext={point[0]+" rpm"} min="0" max={points.length-1} value={index} oninput={e=>select(e.currentTarget.valueAsNumber)}/>
    <strong>{showingDelta?"Δ ":""}{differenceLabel(point[1],1)} {power}</strong>
    <strong class="torque">{showingDelta?"Δ ":""}{differenceLabel(point[2],1)} {torque}</strong>
  </div>
</section>

<style>
  section {display:flex;flex-direction:column;flex:1 0 auto;min-width:0;min-height:0;margin:var(--space-2) var(--view-pad);padding:var(--space-2) var(--view-pad);background:var(--panel)}
  section>:not(svg) {flex:none}
  .row,.peaks {display:flex;align-items:center;gap:var(--space-2) var(--space-3);flex-wrap:wrap}
  .peaks,.cursor {font-family:var(--mono);font-variant-numeric:tabular-nums;justify-content:space-between}
  .peaks {padding-bottom:var(--space-2)}
  .row span,.peaks span,p {font-family:var(--ui);color:var(--dim);overflow-wrap:anywhere}
  button,input {min-height:var(--control-sm)}
  strong,g {color:var(--chart)}
  strong:last-child,.torque {color:var(--warn)}
  strong::before {content:"";display:inline-block;width:.6em;height:.6em;background:currentColor;margin-right:var(--space-1)}
  strong:first-of-type::before {border-radius:50%}
  svg {flex:1 0 10rem;width:100%;height:10rem;max-height:46vh;display:block;fill:var(--dim);font:14px var(--mono);font-variant-numeric:tabular-nums;cursor:crosshair}
  @container logger (height < 54em) {
    svg {font-size:18px}
  }
  line {stroke:var(--line);stroke-width:1}
  .zero {stroke:var(--dim)}
  polyline {stroke:currentColor;fill:none;stroke-width:2.5;stroke-linejoin:round}
  circle,rect {stroke:currentColor;stroke-width:2.5;fill:var(--panel)}
  .active {fill:currentColor}
  input {min-width:5em;flex:1;accent-color:var(--chart)}
</style>
