<script lang="ts">
  import {invoke} from "@tauri-apps/api/core";
  import {isRecordingSelection, type View, type AnalysisSelection, type AnalysisSource} from "./logger";
  import {coarseTicks} from "./surface";
  import {differenceLabel,scaleLabels} from "./numeric";

  type Kind = "maf" | "injector";
  type Report = {
    total:number; accepted:number; coverage:[number,number]|null; rejected:Record<string,number>;
    points: [number,number][]; fit: [number,number][]; missing: string[]; problem: string|null;
    flow_ccmin: number|null; latency_ms: number|null;
  };
  let {view,kind,selection}: {view:View;kind:Kind;selection?:AnalysisSelection} = $props();

  const defaults = {
    maf_voltage:"P18", maf:"P12", rpm:"P8", iat:"P11", ect:"P2", afr:"P58", load:"E2",
    pulse_width:"P21", learning:"E19", correction:"E13", closed_loop:"E218", throttle:"E23"
  };
  const labels = {
    maf_voltage:"MAF voltage", maf:"Mass airflow", rpm:"Engine speed", iat:"Intake air temp",
    ect:"Coolant temp", afr:"Measured AFR", load:"Engine load", pulse_width:"Pulse width",
    learning:"Learning", correction:"Correction", closed_loop:"Closed loop", throttle:"Throttle"
  };
  const limits = {
    afr_min:13, afr_max:16, rpm_min:0, rpm_max:4500, maf_min:0, maf_max:100,
    mafv_min:1.2, mafv_max:2.6, ect_min:70, iat_max:100, dmafv_dt_max:0.1, tip_in_max:50
  };
  const names = {
    afr_min:"AFR min", afr_max:"AFR max", rpm_min:"RPM min", rpm_max:"RPM max",
    maf_min:"MAF min", maf_max:"MAF max", mafv_min:"Voltage min · V", mafv_max:"Voltage max · V",
    ect_min:"Coolant min · °C", iat_max:"Intake max · °C", dmafv_dt_max:"Voltage rate · V/s", tip_in_max:"Throttle rate · %/s"
  };
  const gates = {
    afr:"AFR", rpm:"RPM", maf:"Airflow", iat:"Intake temperature", ect:"Coolant temperature",
    throttle:"Throttle rate", voltage_rate:"Voltage rate"
  };
  type Gate = keyof typeof gates;
  const switches = Object.keys(gates) as Gate[];
  const control:Partial<Record<keyof typeof limits,Gate>> = {
    afr_min:"afr",afr_max:"afr",rpm_min:"rpm",rpm_max:"rpm",maf_min:"maf",maf_max:"maf",
    ect_min:"ect",iat_max:"iat",dmafv_dt_max:"voltage_rate",tip_in_max:"throttle"
  };
  const allOn={afr:true,rpm:true,maf:true,iat:true,ect:true,throttle:true,voltage_rate:true};
  let enabled=$state({...allOn});
  const skipped=$derived(switches.filter(key=>!enabled[key]));

  let order = $state(6), stoich = $state(14.7), density = $state(732);
  let channels = $state({...defaults});
  let filters = $state({...limits});
  let busy = $state(false);
  let failure = $state("");
  let receipt=$state("");
  let bridge:BroadcastChannel;
  $effect(()=>{
    bridge=new BroadcastChannel("logger-correction");
    bridge.onmessage=({data})=>{
      if(data?.kind!==kind || data.request)return;
      if(data.error){failure=data.error;receipt="";}
      if(data.opened)receipt="Review opened in "+data.opened;
    };
    return ()=>bridge.close();
  });
  let captured = $state.raw<View>();
  let clip = $state.raw<AnalysisSelection>();
  let result = $state.raw<Report>();
  const maf = $derived(kind === "maf");
  const roles = $derived((Object.keys(defaults) as (keyof typeof defaults)[]).filter(key =>
    !(maf ? ["load","pulse_width"] : ["learning","correction"]).includes(key)
    && !(key in enabled && !enabled[key as Gate]) && (maf || key!=="maf_voltage" || enabled.voltage_rate)));
  const bounds = $derived((Object.keys(limits) as (keyof typeof limits)[]).filter(key=>maf || !key.startsWith("mafv_")));
  const available = $derived(new Set(selection?.interval.units.map(([id])=>id)??view.entries.map(e=>e.id)));
  const options = $derived(view.rows.filter(c=>!c.problem && available.has(c.id)));
  const missing = $derived(roles.filter(key=>(maf || key!=="maf_voltage") && !options.some(c=>c.id===channels[key])));
  const count=$derived(selection?selection.interval.last-selection.interval.first+1:view.samples.length);
  const duplicateTrim=$derived(maf && channels.learning===channels.correction);
  const fixed=$derived(isRecordingSelection(view,selection));
  const readable=$derived(view.connected || fixed);
  const moving=$derived(view.playing && !fixed);
  const ready = $derived(readable && !moving && count > 0 && !missing.length && !duplicateTrim);
  const report = $derived(captured?.session===view.session && clip===selection &&
    (clip || captured?.count===view.count && captured?.entries.every(e=>view.entries.some(v=>v.id===e.id && v.units===e.units))) ? result : undefined);
  const canReview = $derived(ready && report?.fit.length && !report.problem && !report.missing.length);
  const request = $derived({kind,order,channels:{...channels},filters:{...filters},skip_filters:skipped,stoich_afr:stoich,fuel_density:density});
  let analyzed: {request:typeof request;source:AnalysisSource} | undefined;

  function clear() {
    result = undefined;
    failure = "";
    receipt="";
  }

  function reset() {
    channels = {...defaults};
    filters = {...limits};
    enabled={...allOn};
    order = 6; stoich = 14.7; density = 732;
    clear();
  }

  async function analyze() {
    if(!ready || busy)return;
    clear();
    busy = true;
    captured = view;
    clip = selection;
    analyzed = {request,source:{session:view.session,count:view.count,interval:selection?.interval}};
    try { result = await invoke<Report>("corrections", analyzed); }
    catch (error) { failure = String(error); }
    finally { busy = false; }
  }

  function review() {
    if (!canReview || !analyzed) return;
    failure="";
    receipt="Waiting for the editor…";
    try{bridge.postMessage({kind,...analyzed});}
    catch(error){failure=String(error);receipt="";}
  }

  function axis(values:number[], minimumSpan:number) {
    const min=Math.min(...values), max=Math.max(...values);
    // Leave room for markers and center flat fits, including solver roundoff.
    const margin=Math.max((max-min)*.05, (minimumSpan-(max-min))/2);
    const low=min-margin, high=max+margin;
    return {ticks:coarseTicks(low,high,5,false), fraction:(v:number)=>(v-low)/(high-low)};
  }

  const plot = $derived.by(() => {
    if (!report?.points.length) return;
    const data = [...report.points,...report.fit];
    const x=axis(data.map(p=>p[0]),.01), y=axis(data.map(p=>p[1]),maf?1:.001);
    const horizontal = (v:number)=>76+504*x.fraction(v);
    const vertical = (v:number)=>250-220*y.fraction(v);
    return {x,y,horizontal,vertical,line:report.fit.map(([x,y])=>horizontal(x)+","+vertical(y)).join(" ")};
  });
  function coverage(low:number,high:number){
    const labels=[low,high].map(v=>differenceLabel(v,3));
    return (low!==high && labels[0]===labels[1]?scaleLabels([low,high]):labels).join("–");
  }
</script>

<section aria-label={maf?"MAF analysis":"Injector analysis"}>
  <p>{view.source} · {count} {selection?"selected":"recent"} samples. Check channel IDs and units before analysis.</p>
  <form onsubmit={event=>{event.preventDefault();void analyze();}} oninput={clear}>
    <fieldset aria-busy={busy} disabled={busy}>
      <details open={!!missing.length || duplicateTrim}>
        <summary>Channels {missing.length ? "· "+missing.length+" missing" : ""}</summary>
        <div class="fields">
          {#each roles as key}
            <label>{labels[key]}{!maf && key==="maf_voltage" ? " (optional)" : ""}
              <select bind:value={channels[key]}>
                {#if !options.some(c=>c.id===channels[key])}
                  <option disabled value={channels[key]}>{channels[key]} · unavailable</option>
                {/if}
                {#each options as row}
                  <option value={row.id}>{row.id} · {row.name} {row.units}</option>
                {/each}
              </select>
            </label>
          {/each}
        </div>
      </details>
      <details>
        <summary>Sample filters{skipped.length?" · "+skipped.length+" off":""}</summary>
        <div class="switches" role="group" aria-label="Enabled filters">
          {#each switches as key}
            <label><input type="checkbox" bind:checked={enabled[key]} />{gates[key]}</label>
          {/each}
        </div>
        <div class="fields">
          {#each bounds as key}
            {@const gate=control[key]}
            {#if !gate || enabled[gate]}
              <label>{names[key]}<input required type="number" step="any" bind:value={filters[key]}/></label>
            {/if}
          {/each}
        </div>
      </details>
      <div class="actions">
        {#if maf}
          <label>Polynomial order <input required type="number" min="3" max="20" bind:value={order}/></label>
        {:else}
          <label>Stoich AFR <input required type="number" min="1" max="30" step="any" bind:value={stoich}/></label>
          <label>Fuel density · g/L <input required type="number" min="1" max="2000" step="any" bind:value={density}/></label>
        {/if}
        <div class="commands">
          <button class:primary={!canReview} disabled={!ready}>Analyze</button>
          <button type="button" onclick={reset}>Reset</button>
        </div>
      </div>
    </fieldset>
  </form>
  {#if skipped.length}<p class="skipped" role="status">Filters off · {skipped.map(k=>gates[k]).join(", ")}. More samples may qualify.</p>{/if}
  {#if busy}<p role="status">Analyzing samples…</p>
  {:else if failure}<p class="failed" role="alert">{failure}</p>
  {:else if duplicateTrim}<p class="failed" role="alert">Choose different channels for Learning and Correction to avoid adding the same trim twice.</p>
  {:else if !readable || !count}<p>Capture or replay samples containing the required channels.</p>
  {:else if moving}<p>Pause the logger to analyze these samples.</p>
  {:else if missing.length}<p>Assign channels for {missing.map(key=>labels[key]).join(", ")}.{#if missing.some(k=>k in gates)} You can turn off optional checks under Sample filters.{/if}</p>
  {:else if report}
    <div class="actions result">
      <strong class="copyable">{report.accepted} accepted · {report.total-report.accepted} rejected</strong>
      {#if !maf && report.flow_ccmin!=null && report.latency_ms!=null}
        <span class="copyable">{differenceLabel(report.flow_ccmin,1)} cc/min · {differenceLabel(report.latency_ms,3)} ms</span>
      {/if}
      <button class:primary={!!canReview} disabled={!canReview} onclick={review}>Review in editor</button>
    </div>
    {#if report.coverage}
      {@const [low,high]=report.coverage}
      <p class="coverage copyable">Measured <span>{coverage(low,high)} {maf?"V":"ms"}</span>
        {#if maf}
          · Apply range <span>{filters.mafv_min}–{filters.mafv_max} V</span>
          {#if low>filters.mafv_min || high<filters.mafv_max} · <b>Extrapolation outside measured voltages</b>{/if}
        {:else}
          · Latency estimated at zero delivery
        {/if}
      </p>
    {/if}
    {#if report.accepted!==report.total}
      <div class="rejected" aria-label="Rejected samples">
        {#each Object.entries(report.rejected) as [reason,count]}
          <span>{reason} · {count}</span>
        {/each}
      </div>
    {/if}
    {#if report.accepted>report.points.length}<p>Showing {report.points.length} points. The fit uses all accepted readings.</p>{/if}
    {#if report.problem}
      <p class="failed" role="alert">{report.problem}</p>
    {:else if report.missing.length}
      <p>Missing channels · {report.missing.join(", ")}</p>
    {:else if canReview}
      <p role="status">{receipt || "Review the proposed changes on the active table before applying them."}</p>
    {/if}
    {#if plot}
      <svg viewBox="0 0 610 315" role="img" aria-label={maf?"Total fuel trim by MAF voltage":"Fuel volume by injector pulse width"}>
        {#each plot.y.ticks as value}
          {@const y=plot.vertical(value)}
          <line x1="76" x2="580" y1={y} y2={y} stroke="var(--line)"/>
          <text x="69" y={y+5} text-anchor="end">{value}</text>
        {/each}
        {#each plot.x.ticks as value}
          {@const x=plot.horizontal(value)}
          <line x1={x} x2={x} y1="30" y2="250" stroke="var(--line)"/>
          <text x={x} y="269" text-anchor="middle">{value}</text>
        {/each}
        <path d="M76 30V250H580" stroke="var(--dim)" fill="none"/>
        <text class="caption" x="76" y="16">{maf?"Total fuel trim (%)":"Fuel (cc)"}</text>
        <text class="caption" x="322" y="297" text-anchor="middle">{maf?"MAF sensor voltage (V)":"Injector pulse width (ms)"}</text>
        <polyline points={plot.line} fill="none" stroke="var(--warn)" stroke-width="2"/>
        {#each report.points as [x,y]}
          <circle cx={plot.horizontal(x)} cy={plot.vertical(y)} fill="var(--chart)" r="3.4">
            <title>{Number(x.toPrecision(12))} {maf?"V":"ms"} · {Number(y.toPrecision(12))} {maf?"%":"cc"}</title>
          </circle>
        {/each}
      </svg>
    {/if}
  {/if}
</section>

<style>
  section {padding:0 var(--view-pad);min-width:0;flex:none}
  section:has(svg) {display:flex;flex-direction:column;flex:1;min-height:0}
  section:has(svg)>:not(svg) {flex:none}
  section:has(svg) p {margin-block:var(--space-1)}
  p {margin:var(--space-2) 0;overflow-wrap:anywhere}
  p:not(.failed,.coverage,[role=status]),label {color:var(--dim)}
  fieldset {
    display:flex;flex-wrap:wrap;
    gap:var(--space-2);border:none;margin:0;padding:0;min-width:0
  }
  fieldset:has(details[open]) details {flex-basis:100%}
  details {flex:1 1 14em;background:var(--panel);min-width:0}
  summary {padding:var(--space-1) var(--space-2);line-height:1.5}
  summary:hover {color:var(--link)}
  .fields {
    display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,14em),1fr));
    gap:var(--space-2) var(--space-3);padding:var(--space-2)
  }
  .fields label {display:grid;min-width:0;align-content:end;gap:var(--space-1)}
  .rejected {display:flex;flex-wrap:wrap;gap:var(--space-2)}
  .rejected,.coverage b,p.skipped[role=status] {color:var(--warn)}
  .switches{display:flex;gap:var(--space-1) var(--space-3);flex-wrap:wrap;padding:var(--space-1) var(--space-2)}
  .switches label{display:flex;align-items:center;gap:var(--space-1);min-height:var(--control-sm)}
  .switches input[type=checkbox]{width:1em;min-height:0;height:1em;padding:0;margin:0}
  .coverage {color:var(--text)}
  fieldset .actions {flex-basis:100%}
  .actions {
    display:flex;align-items:center;flex-wrap:wrap;
    gap:var(--space-2) var(--space-3);margin:0
  }
  .commands {display:flex;gap:var(--space-2);margin-inline-start:auto}
  .commands button {min-width:5em}
  .result {margin-top:var(--space-2)}
  .result button {margin-inline-start:auto;min-width:calc(10em + var(--space-2))}
  .actions label {display:flex;align-items:center;flex-wrap:wrap;gap:var(--space-1)}
  button,summary,input,select {min-height:var(--control-sm)}
  button,select {padding:0 var(--space-2)}
  input {
    font-size:inherit;color:var(--text);padding:0 var(--space-1);background:var(--bg);
    border:1px solid var(--input-line);border-radius:var(--radius);width:6.5em
  }
  .fields input,select {width:100%;min-width:0;color:var(--text)}
  svg {display:block;flex:1;width:100%;min-width:0;min-height:12rem;max-height:clamp(18rem,42vh,30rem);font-size:14px;fill:var(--text)}
  @container logger (height < 54em) {
    svg {font-size:16px}
  }
  svg,strong,span {font-family:var(--mono);font-variant-numeric:tabular-nums}
  .caption {font-family:var(--ui)}
</style>
