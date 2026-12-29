<script lang="ts">
  import {popoverTag} from "./popovers";
  import {invoke} from "@tauri-apps/api/core";
  import {tick} from "svelte";
  import {graphSamples,series,reading,sampleAxis,type View,type Gauge,type PlotOptions,type PlotRanges,
    type Interval,type AnalysisSelection,type AnalysisTarget,type Statistic,type GraphMode,type Overview} from "./logger";
  import {scaleLabels} from "./numeric";
  import {graphTheme} from "./theme";
  import LoggerPlot from "./LoggerPlot.svelte";
  import GridMenu from "./GridMenu.svelte";
  let {view,active,theme,thresholds,command,analyze}:{
    view:View;active:boolean;theme:ReturnType<typeof graphTheme>;thresholds:Map<string,Gauge["threshold"]>;
    command:(name:string,args:object)=>Promise<void>;analyze:(target:AnalysisTarget,source:AnalysisSelection)=>void;
  }=$props();

  let plot=$state<ReturnType<typeof LoggerPlot>>()!,menu=$state<ReturnType<typeof GridMenu>>()!,menuTarget:HTMLElement;
  let picker=$state<HTMLInputElement>()!,choose=$state<HTMLDialogElement>()!;
  let frozen=$state.raw<View>(),overview=$state.raw<Overview>(),comparison=$state.raw<Overview>();
  let frozenLimits=$state.raw<Map<string,Gauge["threshold"]>>();
  let choosing=$state.raw<View>();
  let file=$state(""),failure=$state(""),busy=$state(false);
  let cursor=$state<number>(),end=$state<number>();
  let mode=$state<GraphMode>("Grouped");
  const arrangements:Record<GraphMode,string>={
    Grouped:"Grouped by unit", Split:"Split by channel", Combined:"Combined scale",
    Normalized:"Normalized 0–100%", Compare:"Comparison overlay"
  };
  let pendingSelection=$state(false);
  let ranges=$state.raw<PlotRanges>({}),options=$state.raw<PlotOptions>({});
  const settings=new Map<GraphMode,{ranges:PlotRanges;options:PlotOptions}>();
  let stats=$state.raw<Statistic[]>(),startRow=$state(1),lastRow=$state(1),statsOpen=$state(false);
  let generation=0;
  const shown=$derived(choosing??frozen??view);
  const entries=$derived(shown.entries.filter(e=>e.graph));
  const ids=$derived(new Set(entries.map(e=>e.id)));
  const channels=$derived(shown.rows.filter(r=>ids.has(r.id)));
  const rows=$derived(channels.map((r,i)=>overview?
    series({...r,trace:undefined},i,{...shown,samples:overview.samples},"graph",false):series(r,i,shown,"graph",false)));
  const samples=$derived(overview?.samples??graphSamples(shown));
  const byIndex=$derived(sampleAxis(samples,mode==="Compare"?comparison:undefined));
  const plotted=$derived(samples.length>0 || mode==="Compare"&&!!comparison?.samples.length);
  const csvCount=$derived(overview?.count??samples.length);
  const origin=$derived(overview?.origin??shown.graph_origin??0);
  const transformed=$derived(mode==="Normalized"||Object.values(options).some(o=>typeof o==="object"&&
    (o.transform&&o.transform!=="raw"||o.bucket&&o.bucket>1)));
  function sequence(i:number){return samples[i].sequence??shown.count-samples.length+i;}
  function indexAt(sequenceNumber?:number){
    if(sequenceNumber===undefined)return samples.length-1;
    const i=samples.findIndex((_,i)=>sequence(i)>=sequenceNumber);
    return i<0?samples.length-1:i;
  }
  const point=$derived(indexAt(cursor));
  const other=$derived(end===undefined?undefined:indexAt(end));
  const first=$derived(other===undefined?0:Math.min(point,other));
  const last=$derived(other===undefined?samples.length-1:Math.max(point,other));
  const intervalCount=$derived(other===undefined||!samples.length?0:sequence(last)-sequence(first)+1);
  const intervalHint=$derived(intervalCount?"Save original readings for all channels in the primary recording, including both endpoints":"Select an interval with A / B");
  const full=$derived(!!overview && overview.count>samples.length);
  const clock=$derived(samples.length?scaleLabels([samples[point].timestamp_ms,samples[other??point].timestamp_ms],15):[]);
  const elapsed=$derived(samples.length && !byIndex && origin!==0 ?
    scaleLabels([samples[point],samples[other??point]].map(s=>(s.timestamp_ms-origin)/1000),15):[]);
  function interval(a:number,b:number):Interval{
    return {session:shown.session,first:a,last:b,units:channels.map(r=>[r.id,r.units])};
  }
  // Include recorded channels even when the operator graphs only one of them.
  const recordedRows=$derived(shown.rows.filter(r=>!r.problem&&(!!shown.total||shown.entries.some(e=>e.id===r.id))));
  function selection():AnalysisSelection{
    return {interval:{...interval(sequence(first),sequence(last)),units:recordedRows.map(r=>[r.id,r.units])},source:shown.source,
      fromMs:samples[first].timestamp_ms,toMs:samples[last].timestamp_ms};
  }
  function changeMode(next:GraphMode){
    if(mode===next)return;
    settings.set(mode,{ranges,options});
    mode=next;
    const saved=settings.get(mode);
    ranges=saved?.ranges??{};
    options=saved?.options??{};
  }
  function clear(keepCursors=false){
    settings.clear();
    if(!keepCursors)cursor=end=undefined;
    stats=undefined;
    statsOpen=false;
    options={};ranges={};
  }
  function freeze(snapshot:View){
    // The host replaces this map when selection units or warnings change.
    frozenLimits=thresholds;
    frozen=snapshot;
  }
  export function reset(next:View,restart:boolean){
    generation++;
    busy=false;failure="";
    pendingSelection=false;
    const selected=next.entries.filter(e=>e.graph);
    if(!restart && frozen && selected.length){
      // Only a subset with unchanged units can be drawn from the paused samples.
      const paused=new Map(frozen.entries.filter(e=>e.graph).map(e=>[e.id,e.units]));
      pendingSelection=selected.some(e=>paused.get(e.id)!==e.units);
      if(!pendingSelection){
        frozen={...frozen,entries:next.entries};
        clear(true);
      }
      return;
    }
    frozen=overview=undefined;
    if(restart){comparison=undefined;file="";mode="Grouped";}
    clear();
  }
  function follow(){
    generation++;busy=false;
    if(overview||pendingSelection)clear();
    overview=undefined;
    pendingSelection=false;
    frozen=cursor=end=stats=undefined;
    statsOpen=false;
    ranges={values:ranges.values};
  }
  function inspect(a:number,b?:number){
    cursor=sequence(a);
    end=b===undefined?undefined:sequence(b);
    if(b!==undefined&&!frozen)freeze(view);
    if(statsOpen&&!busy)void measure();
  }
  async function measure(){
    if(!frozen)freeze(view);
    statsOpen=true;stats=undefined;
    const current=++generation;
    failure="";
    try{
      const result=await invoke<Statistic[]>("interval_stats",{interval:interval(sequence(first),sequence(last))});
      if(current===generation)stats=result;
    }catch(e){if(current===generation)failure=String(e);}
  }
  async function load(first:number,last:number){
    // An explicit reload uses the current selection, even with a paused preview.
    const request:Interval={session:view.session,first,last,
      units:view.entries.filter(e=>e.graph).map(e=>[e.id,e.units])};
    if(!shown.total || first<0 || last>=shown.total || first>last || !Number.isInteger(first)||!Number.isInteger(last)){
      failure="Choose a valid range of recording rows.";return;
    }
    const current=++generation;
    busy=true;failure="";
    try{
      const data=await invoke<Overview>("graph_overview",{interval:request});
      if(current!==generation)return;
      freeze(view);overview=data;pendingSelection=false;clear();
      startRow=first+1;lastRow=last+1;
    }catch(e){if(current===generation)failure=String(e);}
    finally{if(current===generation)busy=false;}
  }
  function zoom(){
    if(shown.total && full){void load(sequence(first),sequence(last));return;}
    const time=(i:number)=>byIndex?samples[i].sequence??i:(samples[i].timestamp_ms-origin)/1000;
    const low=time(first),high=time(last);
    if(low===high){failure="Choose two different time positions.";return;}
    ranges={...ranges,time:{low,high}};
  }
  async function compare(input:HTMLInputElement){
    const ref=input.files?.[0];input.value="";
    if(!ref)return;
    const current=++generation;
    busy=true;failure="";
    try{
      const data=await invoke<Overview>("graph_overview",{csv:await ref.text()});
      if(current!==generation)return;
      if(!data.units.some(([id,unit])=>channels.some(r=>r.id===id&&r.units===unit)))throw Error("No matching channel IDs and units in this recording.");
      comparison=data;file=ref.name;
      changeMode("Compare");ranges={};
    }catch(e){if(current===generation)failure=String(e);}
    finally{if(current===generation)busy=false;}
  }
  function saveInterval(){
    if(intervalCount&&!busy)return save("CSV",false,selection().interval);
  }
  async function save(kind:"SVG"|"PNG"|"CSV",copy=false,selected?:Interval){
    failure="";
    try{
      if(kind==="CSV" && (overview||selected)) {
        const text=await invoke<string|null>("graph_csv",{interval:selected??interval(sequence(0),sequence(samples.length-1)),save:!copy});
        if(text===null)await command("status",{});
        else await navigator.clipboard.writeText(text);
        return;
      }
      const content=kind==="SVG"?plot.svg():kind==="PNG"?await plot.png():plot.csv();
      if(copy){
        if(typeof content==="string")await navigator.clipboard.writeText(content);
        else await navigator.clipboard.write([new ClipboardItem({"image/png":new Blob([content],{type:"image/png"})})]);
      }else if(kind==="SVG")await command("savePlot",{svg:content});
      else{
        const bytes=typeof content==="string"?new TextEncoder().encode(content):content;
        await command("savePlotData",{data:Array.from(bytes)});
      }
    }catch(e){failure=kind+" export failed. "+String(e);}
  }
  function graphMenu(e:MouseEvent){
    menuTarget=e.currentTarget as HTMLElement;
    menu.open(e.clientX,e.clientY,[
      {name:"View All", disabled:!plotted, run:()=>{plot.viewAll();menuTarget.focus();}},
      {name:"Auto range", key:"Home", run:()=>{ranges={};menuTarget.focus();}},
      {name:"Plot options…",run:()=>{menuTarget.focus();plot.configure();}},
      ...(["SVG","PNG","CSV"] as const).flatMap(kind=>[true,false].map(copy=>({
        name:(copy?"Copy ":"Save ")+kind,disabled:kind==="CSV"?!samples.length:!plotted,run:()=>save(kind,copy)
      }))),
      {name:"Save interval as CSV",disabled:!intervalCount||busy,hint:intervalHint,run:saveInterval}
    ]);
  }
</script>

{#if active}
  {#if !rows.length}
    <div class="waiting" role="status">
      <strong>No channels in Review</strong>
      <span>Select channels for this view in Channels (F11).</span>
      <span>Enable Poll and Review.</span>
    </div>
  {:else}
    <div class="tools">
      <div class="graph-actions" class:recorded={!!view.total} role="group" aria-label="Graph controls">
        <div class="group">
          <button class="freeze" onclick={()=>frozen?follow():freeze(view)} disabled={!samples.length&&!frozen}
            title="Freeze the graph while acquisition and recording continue">{frozen?"Resume graph":"Pause graph"}</button>
          <button class="combine" title={mode==="Combined"?"Show one plot per channel":"Overlay all readings on a single scale"} onclick={()=>changeMode(mode==="Combined"?"Split":"Combined")}>{mode==="Combined"?"Split":"Combine"}</button>
          <select aria-label="Graph arrangement" title="Group channels with compatible units and ranges, split them or share one scale" value={mode} onchange={e=>changeMode(e.currentTarget.value as GraphMode)}>
            {#each Object.entries(arrangements) as [choice,label]}
              <option value={choice} disabled={choice==="Compare"&&!comparison}>{label}</option>
            {/each}
          </select>
        </div>
        <div class="group">
          <button class="auto" aria-label="Auto range" title="Auto range (Home)" onclick={()=>ranges={}} disabled={!ranges.time&&!ranges.values}>
            <i aria-hidden="true" style="--icon:url(/icons/reset-view.svg)"></i><span>Auto range</span>
          </button>
          <button onclick={follow} aria-pressed={!frozen&&cursor===undefined&&!ranges.time}>Follow latest</button>
        </div>
        <div class="group">
          {#if view.total}<button disabled={busy} onclick={()=>load(0,view.total!-1)}>Full recording</button>{/if}
          <button onclick={()=>picker.click()} disabled={busy}>Compare CSV…</button>
          <input hidden type="file" accept=".csv" bind:this={picker} aria-label="Comparison CSV" onchange={e=>compare(e.currentTarget)}/>
        </div>
        <button class="plot-options" aria-label="Plot options…" title="Plot options…" onclick={()=>plot.configure()}>
          <i aria-hidden="true" style="--icon:url(/icons/settings.svg)"></i><span>Plot options…</span>
        </button>
      </div>
    </div>
    {#if overview}
      <div class="range">
        <label>From row <input type="number" min="1" max={view.total} bind:value={startRow}/></label>
        <label>To row <input type="number" min="1" max={view.total} bind:value={lastRow}/></label>
        <button disabled={busy} onclick={()=>load(startRow-1,lastRow-1)}>Show range</button>
        <span>{full?samples.length+" overview points · ":""}{overview.count} {overview.count===1?"row":"rows"}</span>
      </div>
    {/if}
    {#if mode==="Compare"&&comparison}
      <div class="range">
        <span>Dashed · {file} · {!samples.length?"reference only":byIndex?"aligned by sample number":"aligned by elapsed time"} · {comparison.units.filter(([id,units])=>channels.some(c=>c.id===id&&c.units===units)).length} matching channels</span>
        <button onclick={()=>{comparison=undefined;changeMode("Grouped");}}>Remove comparison</button>
      </div>
      {#if comparison.csv_warning}<small class="csv-warning" role="status">Comparison · {comparison.csv_warning}</small>{/if}
    {/if}
    {#if busy}<small role="status">Loading recording…</small>
    {:else if pendingSelection}<small role="status">Resume graph to show the new channels or units.</small>{/if}
    {#if mode==="Combined"&&rows.some(row=>row.units!==rows[0].units)}<small>All units share one scale. Choose Normalized to compare trends.</small>{/if}
    {#if byIndex && Object.values(options).some(o=>typeof o==="object"&&o.transform==="derivative")}
      <small>Repeated timestamps. Showing readings instead of rates per second.</small>
    {:else if transformed}<small>{mode==="Normalized"?"Each channel scaled to 0–100%. ":"Transformed display. "}Cursor values and CSV use original readings.</small>{/if}
    {#if failure}<div class="failed" role="alert">{failure}</div>{/if}
    <LoggerPlot bind:this={plot} {rows} {samples} {mode} {origin} {theme} thresholds={frozen&&frozenLimits?frozenLimits:thresholds} {point} {other} {inspect}
      {comparison} bind:ranges bind:options menu={graphMenu}/>
    {#if samples.length}
      <div class="cursors">
        {#snippet timestamp(i:number)}
          {#if elapsed.length}<span class="elapsed">{elapsed[i]} s</span>{/if}
          <span class="basis">{shown.total!=null?"File time":"Timestamp"}</span>
          <span>{clock[i]} ms</span>
        {/snippet}
        <button aria-pressed={other!==undefined} onclick={()=>inspect(point,other===undefined?(point?0:samples.length-1):undefined)}>A / B</button>
        <label>A<input type="range" aria-label="Graph sample" min="0" max={samples.length-1} value={point}
            aria-valuetext={samples[point].timestamp_ms+" ms"} oninput={e=>inspect(e.currentTarget.valueAsNumber,other)}/>
          {@render timestamp(0)}
        </label>
        {#if other!==undefined}
          <label>B<input type="range" aria-label="Cursor B" min="0" max={samples.length-1} value={other}
            aria-valuetext={samples[other].timestamp_ms+" ms"} oninput={e=>inspect(point,e.currentTarget.valueAsNumber)}/>
            {@render timestamp(1)}
          </label>
          <strong>Δ {Number((samples[other].timestamp_ms-samples[point].timestamp_ms).toPrecision(12))} ms</strong>
          <button disabled={first===last} onclick={zoom}>Zoom interval</button>
        {/if}
      </div>
    {:else if mode!=="Compare" || !comparison}
      <div class="waiting" role="status">
        <strong>Waiting for samples</strong>
        {#if frozen}Resume the graph to see new readings.
        {:else if !view.connected}Connect a source or open a recording to see the selected channels.
        {:else if view.ended}The recording has ended. Open a recording to start again.
        {:else if view.playing}Waiting for the selected channels to report values.
        {:else if view.port}Choose Resume to collect readings.
        {:else}Choose Play to start replay or Step to show one sample.
        {/if}
      </div>
    {/if}
    <div class="exports">
      <button disabled={!samples.length||busy} onclick={async()=>{
        // Keep the displayed range stable while choosing. Cancel restores live follow.
        choosing=shown;
        await tick();
        choose.showModal();
      }}>Analyze selection…</button>
      <button aria-expanded={statsOpen} disabled={!samples.length||busy} onclick={()=>{if(statsOpen)statsOpen=false;else void measure();}}>Statistics</button>
      {#if samples.length}<small>CSV · {csvCount} loaded rows</small>{/if}
      <button class="export" popovertarget="graph-export" disabled={!plotted}>
        Export
        <svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16">
          <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
        </svg>
      </button>
      <svelte:element this={popoverTag} id="graph-export" popover="auto" role="group" aria-label="Export graph and data">
        <small>Displayed graph</small>
        <button popovertarget="graph-export" popovertargetaction="hide" disabled={!plotted} onclick={()=>save("SVG",true)}>
          <i aria-hidden="true" style="--icon:url(/icons/copy.svg)"></i>Copy SVG
        </button>
        {#each (["SVG","PNG","CSV"] as const) as kind}
          {#if kind==="CSV"}<small>All loaded rows</small>{/if}
          <button popovertarget="graph-export" popovertargetaction="hide" disabled={kind==="CSV"?!samples.length:!plotted}
            title={kind==="CSV"?"Export all "+csvCount+" loaded rows, independent of cursors":"Export displayed graph"} onclick={()=>save(kind)}>
            <i aria-hidden="true" class="save"></i>Save {kind}
          </button>
        {/each}
        <small>{intervalCount?"A / B · "+intervalCount+(intervalCount===1?" row":" rows"):"Select an interval with A / B"}</small>
        <button popovertarget="graph-export" popovertargetaction="hide" disabled={!intervalCount||busy} title={intervalHint} onclick={saveInterval}>
          <i aria-hidden="true" class="save"></i>Save interval as CSV
        </button>
      </svelte:element>
    </div>
    {#if statsOpen&&!stats&&!failure}<small role="status">Calculating statistics…</small>{/if}
    {#if statsOpen&&stats&&samples.length}
      <div class="stats">
        <table>
          <thead><tr><th>Channel</th><th>Count</th><th>Min</th><th>Mean</th><th>Max</th><th>B − A</th></tr></thead>
          <tbody>
            {#each stats as r}
              {@const row=rows.find(item=>item.id===r.id)}
              {@const a=reading(samples[point],r.id)}
              {@const b=other===undefined?undefined:reading(samples[other],r.id)}
              {#if row}
                <tr><td>{r.id} · {row.units}</td><td>{r.count}</td><td>{row.format(r.min??undefined,true)}</td>
                <td>{row.format(r.mean??undefined,true)}</td><td>{row.format(r.max??undefined,true)}</td>
                <td>{row.format(a!==undefined&&b!==undefined?b-a:undefined)}</td></tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    <dialog aria-label="Analyze selection" bind:this={choose} onclose={()=>choosing=undefined}>
      {#if choosing && samples.length}
        <h2>Analyze selection</h2>
        <p>{shown.source} · rows {sequence(first)+1}–{sequence(last)+1} · {samples[first].timestamp_ms}–{samples[last].timestamp_ms} ms</p>
        <p>{recordedRows.map(c=>c.id+" "+c.units).join(" · ")}</p>
        <div class="destinations">
          {#each (["Dyno","AFR","MAF","Injector"] as const) as name}
            <button onclick={()=>{
              if(!frozen)freeze(shown);
              choosing=undefined;
              choose.close();
              analyze(name,selection());
            }}>{name==="Dyno"?"Dyno + ET":name}</button>
          {/each}
          <button onclick={()=>choose.close()}>Cancel</button>
        </div>
      {/if}
    </dialog>
    <GridMenu bind:this={menu} label="Graph commands" back={()=>menuTarget.focus()}/>
  {/if}
{/if}

<style>
  small.csv-warning{color:var(--warn);overflow-wrap:anywhere}
  .waiting{display:grid;flex:1;align-content:center;justify-items:center;text-align:center;padding:var(--space-4);gap:var(--space-2);color:var(--dim)}
  .waiting strong{font-size:1.15em;color:var(--text)}
  button,select,input{min-height:var(--control-sm)}
  .tools,.range,.cursors,.exports{display:flex;align-items:center;gap:var(--space-1);padding:var(--space-1) var(--view-pad);min-width:0;overflow:auto;scrollbar-width:thin;white-space:nowrap;flex:none;background:var(--panel)}
  .tools{container:review-tools / inline-size}
  .graph-actions{display:grid;width:100%;grid-template-columns:auto 1fr auto auto;align-items:center;gap:var(--space-1) var(--space-3)}
  .group{display:flex;align-items:center;gap:var(--space-1);min-width:0}
  .freeze{min-width:8.5em;margin-right:var(--space-2)}
  .combine{min-width:5.8em}
  .plot-options{justify-self:end}
  .graph-actions i{width:var(--icon-md);height:var(--icon-md)}
  .auto i{display:none}
  /* The arrangement selector retains all modes when the shortcut won't fit. */
  @container review-tools (width < 70em){
    .recorded .combine,.recorded .plot-options span{display:none}
    .recorded .plot-options{min-width:var(--control-md)}
  }
  @container review-tools (width < 61em){
    .plot-options span{display:none}
    .graph-actions{column-gap:var(--space-2)}
    .graph-actions button,.graph-actions select{padding-inline:var(--space-1)}
    .plot-options,.auto{min-width:var(--control-md)}
  }
  @container review-tools (width < 55em){
    .combine{display:none}
    .recorded{grid-template-columns:minmax(0,1fr) auto}
    .recorded .plot-options span{display:inline}
  }
  @container review-tools (width < 45em){
    .graph-actions{grid-template-columns:minmax(0,1fr) auto}
    .plot-options span{display:inline}
    .group select{min-width:0}
  }
  @container review-tools (width < 35em){
    .auto span{display:none}
    .auto i{display:block}
    .freeze{min-width:7.5em;margin-right:0}
  }
  @container logger (height >= 39em){
    .cursors{flex-wrap:wrap}
  }
  .exports button:first-child{font-weight:600}
  .exports>small{margin-left:auto;white-space:normal;text-align:right;font-variant-numeric:tabular-nums}
  .export{margin-left:auto;anchor-name:--review-export}
  .exports>small+.export{margin-left:0}
  .exports:has(:is(:popover-open,:global([open]))) .export{border-color:var(--focus)}
  #graph-export:is(:popover-open,:global([open])){
    display:grid;position:fixed;position-anchor:--review-export;margin:0;
    inset:auto var(--space-4) var(--space-4) auto;
    right:anchor(right);bottom:calc(anchor(top) + var(--space-1));position-try-fallbacks:flip-block;
    min-width:13em;max-height:calc(100dvh - var(--space-4));overflow:auto;
    background:var(--panel);color:var(--text);border:1px solid var(--line);border-radius:var(--radius);padding:var(--space-1)
  }
  #graph-export button{justify-content:flex-start;background:transparent;border-color:transparent}
  #graph-export button:enabled:hover{background:var(--hover)}
  #graph-export small:not(:first-child){margin-top:var(--space-2)}
  .range,.exports{background:var(--bg)}
  small,.range span{padding:var(--space-1) var(--space-2);color:var(--dim)}
  .range input{width:6em;font:1em var(--mono);background:var(--control);color:inherit;border:1px solid var(--input-line);padding:var(--space-1)}
  .cursors label{flex:1;display:flex;align-items:center;gap:var(--space-2);color:var(--chart)}
  .cursors label+label{color:var(--warn)}
  .cursors input{flex:1;min-width:5em;width:auto;accent-color:currentColor;color:inherit}
  .cursors span,.cursors strong{font:.9em var(--mono)}
  .cursors .basis{font-family:var(--ui);color:var(--dim)}
  .cursors{container-type:inline-size}
  @container (width < 32em){
    .cursors .elapsed{display:none}
  }
  .cursors span,.cursors strong,td{font-variant-numeric:tabular-nums;user-select:text}
  .stats{max-height:13em;overflow:auto;flex:none}
  table{width:100%;font:.94em var(--mono);text-align:right}
  th,td{padding:var(--space-1) var(--space-2)}
  th{font-family:var(--ui)}
  p{color:var(--dim);padding:var(--space-2)}
  dialog{max-width:min(38em,95vw)}
  .destinations{display:flex;flex-wrap:wrap;gap:var(--space-2)}
  .destinations button:last-child{margin-left:auto}
  dialog p{padding:0}
</style>
