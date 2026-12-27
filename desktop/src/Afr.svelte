<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { isRecordingSelection, type View, type AnalysisSelection } from "./logger";

  let { view,selection,active }: { view:View;selection?:AnalysisSelection;active:boolean } = $props();
  const labels=["< −0.5","−0.5 to <−0.2","−0.2 to <+0.2","+0.2 to <+0.5","≥ +0.5"];
  type Report = {
    total:number;paired:number;mean_absolute_error:number|null;mean_target:number|null;mean_actual:number|null;
    distribution:number[]; points:[number,number][]; mean_afr_error:number|null };
  let actual=$state("P58"), target=$state("P60");
  let result=$state.raw<Report>();
  let failure=$state("");
  const ids=$derived(new Set(selection?.interval.units.map(([id])=>id)??view.entries.map(e=>e.id)));
  const channels=$derived(view.rows.filter(row=>!row.problem && ids.has(row.id)
    && (/^(afr|a\/f|kg\/kg)$/i.test(row.units.trim())
      || (!row.units && (/afr|air.fuel/i.test(row.name) || ["P58","P60"].includes(row.id))))));
  const available=$derived(channels.some(c=>c.id===actual) && channels.some(c=>c.id===target) && actual!==target);
  const readable=$derived(view.connected || isRecordingSelection(view,selection));
  const points=$derived(result?.points??[]);
  const locations=$derived(new Set(points.map(([x,y])=>x+","+y)).size);
  const low=$derived(Math.floor(Math.min(...points.flat())));
  const high=$derived(Math.max(low+1,Math.ceil(Math.max(...points.flat()))));
  const norm=(n:number)=>(n-low)/(high-low);

  $effect(()=>{
    failure="";
    result=undefined;
    if(!active || !available || !readable || (!selection&&(view.stale || !view.samples.length))) return;
    let current=true;
    invoke<Report>("afr",{actual,target,interval:selection?.interval})
      .then(r=>{if(current)result=r;})
      .catch(e=>{if(current)failure=String(e);});
    return ()=>{current=false;};
  });
</script>

<section class="afr" aria-label="AFR Target analysis">
  <div class="channels">
    <label>Wideband AFR
      <select bind:value={actual}>
        <option value="" disabled>Select measured AFR</option>
        {#each channels as c}<option value={c.id}>{c.name} · {c.id}</option>{/each}
      </select>
    </label>
    <label>Target AFR
      <select bind:value={target}>
        <option value="" disabled>Select target AFR</option>
        {#each channels as c}<option value={c.id}>{c.name} · {c.id}</option>{/each}
      </select>
    </label>
  </div>
  {#if failure}<p role="alert" class="failed">{failure}</p>
  {:else if !available}<p role="status">Select two distinct AFR channels for wideband and target readings.</p>
  {:else if result&&!result.paired}<p role="status">No paired readings in {result.total} samples. Check the selected channels and interval.</p>
  {:else if !readable || !result}<p role="status">Waiting for paired readings from the same sample.</p>
  {:else}
    <div class="metrics copyable">
      <strong>Mean AFR error <b>{result.mean_afr_error?.toFixed(3)}</b></strong>
      <span>Mean absolute error <b>{result.mean_absolute_error?.toFixed(3)}</b></span>
      <span>Wideband <b>{result.mean_actual?.toFixed(2)}</b> · Target <b>{result.mean_target?.toFixed(2)}</b></span>
      <span><b>{result.paired}</b> pairs · <b>{result.total-result.paired}</b> missing · <b>{(100*result.paired/result.total).toFixed(1)}%</b> coverage</span>
    </div>
    <div class="comparison">
    <section class="distribution" aria-label="AFR distribution">
      <strong>Wideband minus target</strong>
      {#each result.distribution as n,i}
        {@const pct=100*n/result.paired}
        <div class="band">
          <span>{labels[i]}</span>
          <div class="rail"><i style:width={pct+"%"} class:center={i===2}></i></div>
          <b title={pct.toFixed(1)+"%"}>{n}</b>
        </div>
      {/each}
      {#if locations<points.length}<small>{points.length} plotted samples share {locations} {locations===1?"position":"positions"}.</small>{/if}
      {#if result.paired>points.length}<small>{points.length} points shown. Statistics include all pairs.</small>{/if}
    </section>
    <svg viewBox="-20 0 580 360" role="img" aria-label="Wideband AFR versus target AFR">
      <path d="M62 20 V314 H530" stroke="currentColor" fill="none"/>
      <path d="M62 314 L530 20" stroke="var(--dim)" stroke-dasharray="5 5"/>
      <g text-anchor="middle" fill="currentColor">
        <text x="296" y="352">Target AFR</text>
        <text transform="translate(-4,167) rotate(-90)">Wideband AFR</text>
        {#each [0,0.5,1] as t}
          <text class="tick" x={62+468*t} y="333">{low+t*(high-low)}</text>
          <text class="tick" x="32" y={318-294*t}>{low+t*(high-low)}</text>
        {/each}
      </g>
      {#each points as [x,y]}
        <circle cx={62+468*norm(x)} cy={314-294*norm(y)} r="3.5" fill="var(--chart)">
          <title>Target {x} · Wideband {y}</title>
        </circle>
      {/each}
    </svg>
    </div>
  {/if}
</section>

<style>
  .afr {padding:var(--space-2) var(--view-pad);min-width:0;container-type:inline-size}
  .channels,.metrics {
    display:grid;grid-template-columns:repeat(2,minmax(0,1fr));
    gap:var(--space-1) var(--space-3);padding-bottom:var(--space-2)
  }
  @container (width < 39em) {
    .channels,.metrics {grid-template-columns:minmax(0,1fr)}
  }
  @container (width >= 65em) {
    .metrics {grid-template-columns:repeat(4,auto);justify-content:space-between}
  }
  label {min-width:0}
  select {display:block;width:100%;min-width:0;min-height:var(--control-sm);margin-top:var(--space-1)}
  .metrics b,.tick,.band {font-family:var(--mono);font-variant-numeric:tabular-nums}
  .metrics b {font-weight:inherit;color:var(--text)}
  .metrics {overflow-wrap:anywhere}
  span {color:var(--dim)}
  p {margin:var(--space-2) 0}
  .comparison {
    display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,21em),1fr));
    padding:var(--space-3);gap:var(--space-3);align-items:center;background:var(--panel)
  }
  .distribution {display:grid;gap:var(--space-3);padding:0}
  .band {display:grid;grid-template-columns:8em minmax(0,1fr) auto;align-items:center;font-size:.94em;gap:var(--space-2);padding:0}
  .rail {display:block;background:var(--bg);height:.75em;padding:0}
  i {display:block;background:var(--chart);height:100%}
  .center {background:var(--good)}
  b {font-weight:normal}
  svg {width:100%;min-width:0;min-height:0;max-height:min(45vh,26em);font-size:20px}
</style>
