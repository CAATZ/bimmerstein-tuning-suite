<script lang="ts">
  import {hidePanel,popoverTag} from "./popovers";
  import { invoke } from "@tauri-apps/api/core";
  import {tick,untrack} from "svelte";
  import {differenceLabel} from "./numeric";

  import DynoGraph from "./DynoGraph.svelte";
  import type {Run,Units} from "./dyno";
  import type {AnalysisSelection,CaptureStatus,View} from "./logger";

  let {onoutput,view,pending,captureCommand,selection,clearSelection}: {
    onoutput:()=>Promise<void>;view:View;pending:boolean;selection?:AnalysisSelection;clearSelection:()=>void;
    captureCommand:(type:string,payload?:object)=>Promise<string|undefined>;
  }=$props();
  type Profile = {
    name:string; car_mass_lb:number; final_ratio:number; roll_coeff:number; drag_coeff:number;
    frontal_area_ft2:number; transmission:string; gear_ratios:number[];
    tire_width_mm:number; tire_aspect_pct:number; wheel_size_in:number;
  };
  type Timer = {csv_warning:string|null; readings:number; missing:number; zero_to_sixty_s:number|null; start_mph:number; start_ms:number; input_unit:string; assumed_unit:boolean; rolling_to_sixty_s:number|null; splits:Record<string,[number,number]>};
  let cars = $state<Profile[]>([{
    name:"Example · manual",car_mass_lb:3200,final_ratio:3.4,roll_coeff:0.012,drag_coeff:0.31,
    frontal_area_ft2:22,transmission:"manual",gear_ratios:[3.1,2.1,1.4,1,0.8],
    tire_width_mm:225,tire_aspect_pct:45,wheel_size_in:17
  }]);
  let car = $state(0);
  const profile = $derived(cars[car]);
  let settings = $state({
    gear_ratio:1.4, rpm_min:2000, rpm_max:6500, tps_min:90, order:9,
    air_temp_c:20, humidity_pct:60, elevation_ft:200, delta_mass_lb:225
  });
  let csv = $state(""), source = $state(""), provenance = $state(""), timed = $state("");
  let units = $state<Units>("Imperial");
  let timing = $state(false);
  let kmh = $state(false);
  let busy = $state(false);
  let error = $state(""), message = $state("");
  let timer = $state.raw<Timer>();
  let run = $state.raw<Run>();
  let reference=$state.raw<Run>(), referenceLabel=$state("");
  let referenceInput=$state<HTMLInputElement>()!;
  const clip=$derived(selection?selection.source+" · rows "+(selection.interval.first+1)+"–"+(selection.interval.last+1)+
    " · "+selection.fromMs+"–"+selection.toMs+" ms":"");
  let input = $state<HTMLInputElement>()!;
  let profileInput = $state<HTMLInputElement>()!;
  let runInput = $state<HTMLInputElement>()!;
  let runMenu = $state<HTMLElement>()!;
  let referenceMenu = $state<HTMLElement>()!;
  const metric = $derived(units === "Metric");
  const last = $derived(timing ? timer : run);
  let inputRevision=$state(0),calculated=$state(""),timedInputs=$state("");
  const inputs=$derived(JSON.stringify([clip,selection?.interval.session,inputRevision,profile,settings]));
  const timingInputs=$derived(JSON.stringify([clip,selection?.interval.session,inputRevision,kmh]));
  const stale=$derived(timing?timer && timedInputs!==timingInputs:run && calculated && calculated!==inputs);
  const smoothingOrders = Array.from({ length: 19 }, (_, i) => i + 1);
  const capture=$derived(view.capture);
  const required=$derived(timing?["P9"]:["P8","P13"]);
  const available=$derived(required.every(id=>view.entries.some(e=>e.id===id)
    && view.rows.some(row=>row.id===id && !row.problem)));
  const canStart=$derived(view.connected && !view.ended && !view.stale && available);
  let startedHere=false;
  let stopButton=$state<HTMLButtonElement>();

  function dyno<T>(type:string, options:object) {
    return invoke<T>("dyno", {action:{type,...options},interval:type==="calculate"||type==="et"?selection?.interval:undefined});
  }

  function choose(index:number) {
    car = index;
    const gears = cars[index].gear_ratios;
    settings.gear_ratio = gears[Math.max(0, gears.length-3)] ?? 1;
  }

  async function perform(work:()=>Promise<void>) {
    busy = true;
    error = ""; message = "";
    try { await work(); }
    catch (e) { error = String(e); }
    finally { busy = false; }
  }

  function load(element:HTMLInputElement, what:"profiles"|"csv"|"open"|"reference") {
    const file = element.files?.[0];
    element.value = "";
    if (!file) return;
    void perform(async () => {
      const text = await file.text();
      if (what === "profiles") {
        cars = await dyno<Profile[]>(what,{xml:text});
        choose(0);
      } else if (what === "open") {
        const next=await dyno<Run>(what,{text});
        if(reference) reference=await convert(reference,next.units);
        run=next;units=next.units;calculated="";
        provenance = file.name + " · loaded run";
        timing = false;
      } else if(what==="reference") {
        reference=await convert(await dyno<Run>("open",{text}),units);
        referenceLabel=file.name;
      } else {
        clearSelection();
        csv = text;inputRevision++;
        source = file.name;
      }
    });
  }

  function recent() {
    void perform(async () => {
      const [data,count] = await invoke<[string,number]>("logger_dyno_input");
      clearSelection();
      csv = data;inputRevision++;
      source = count + " recent logger samples";
    });
  }

  async function calculate(estimate="Offline estimate") {
    const input=selection?"":csv, label=clip||source, signature=timing?timingInputs:inputs;
    if (timing) {
      timer = await dyno<Timer>("et",{csv:input,kmh});
      timedInputs=signature;
      timed = label + " · " + timer.input_unit + (timer.assumed_unit ? " assumed" : " input")
        + (timer.input_unit === "mph" ? "" : " → mph for timing");
    } else {
      run = await dyno<Run>("calculate",{csv:input,profile,settings:{...settings,units}});
      calculated=signature;
      provenance = estimate+" · "+label + " · " + profile.name + " · gear " + settings.gear_ratio +
        " · " + settings.rpm_min + "–" + settings.rpm_max + " rpm";
    }
  }

  async function startCapture(){
    error=message="";
    startedHere=true;
    if(timing)await captureCommand("startEt",{kmh});
    else await captureCommand("startDyno",{profile,settings:{...settings,units}});
    await tick();
    stopButton?.focus();
  }

  async function complete(status:CaptureStatus){
    const data=await captureCommand("takeCapture");
    if(!data)throw new Error("Could not retrieve the captured data.");
    timing=status.timing;
    if(!status.readings){
      throw new Error(status.finished+" · "+(timing?"No P9 speed readings.":"No readings reached the throttle minimum."));
    }
    clearSelection();
    csv=data;
    inputRevision++;
    source=view.source+" · "+status.readings+" captured readings · "+status.finished;
    // Reopening Logger restores the captured input, but its vehicle settings may differ.
    if(!startedHere){
      message="Capture recovered. Check the settings and choose Calculate.";
      return;
    }
    await tick();
    await calculate("Captured estimate");
  }

  $effect(()=>{
    const status=capture;
    if(status?.finished && !pending && !busy && !error){
      untrack(()=>void perform(()=>complete(status)));
    }
  });

  async function convert(value:Run,target:Units){
    return value.units===target?value:dyno<Run>("convert",{run:value,units:target});
  }

  function changeUnits(target:Units) {
    void perform(async () => {
      const next=run?await convert(run,target):undefined;
      if(reference)reference=await convert(reference,target);
      run=next;
      units = target;
    });
  }

  function save() {
    // Disable the settings only after closing the popover. A disabled
    // invoker no longer performs its native hide action in WebView2.
    hidePanel(runMenu);
    void perform(async () => {
      await dyno<string>("save",{run});
      await onoutput();
      message = "Run saved in temporary files.";
    });
  }

</script>

{#snippet chevron()}
  <svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16">
    <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>
{/snippet}

{#if capture}
  <div class="row capture">
    <button bind:this={stopButton} class="primary" disabled={pending || !!capture.finished} onclick={()=>captureCommand("stopCapture")}>Stop capture</button>
    <button disabled={pending} onclick={()=>captureCommand("cancelCapture")}>Cancel capture</button>
    <span role="status">{capture.timing?"Elapsed time":"Power & torque"} ·
      {capture.finished || (!view.playing ? (view.port?"Paused · Resume to collect":"Paused · Play or Step to collect")
        :view.stale?"Waiting for data":capture.readings?"Capturing":capture.timing?"Waiting for speed":"Waiting for throttle ≥ "+settings.tps_min+"%")}
    </span>
    <span class="count">{capture.readings} readings</span>
  </div>
{/if}
<fieldset aria-label="Dyno settings" aria-busy={busy} disabled={busy || pending || !!capture} hidden={!!capture}>
  <div class="row">
    <div class="segments" role="group" aria-label="Analysis mode">
      <button aria-pressed={!timing} onclick={() => timing=false}>Power &amp; torque</button>
      <button aria-pressed={timing} onclick={() => timing=true}>Elapsed time</button>
    </div>
    <div class="group sources" role="group" aria-label="Input source">
      <button class:primary={canStart && !csv && !selection} onclick={startCapture} disabled={!canStart}
        title={available?"Capture incoming samples until the run ends or you stop it":"Select "+required.join(" and ")+" under Channels"}>Start capture</button>
      <button class:primary={!canStart && !csv && !selection} onclick={() => input.click()}>Load log…</button>
      <button onclick={recent} disabled={!view.connected || view.stale || !view.samples.length} aria-label="Use recent samples"
        title="Use up to 200 recent P8, P9 and P13 readings"><span class="full">Use recent samples</span><span class="short">Recent</span></button>
      <input hidden type="file" accept=".csv" data-testid="dyno-csv" bind:this={input} onchange={() => load(input,"csv")}/>
    </div>
  </div>
  {#if timing}
    <div class="row">
      <label>Vehicle Speed (P9) if unit missing <select bind:value={kmh}><option value={false}>mph</option><option value={true}>km/h</option></select></label>
    </div>
  {:else}
    <div class="fields">
      <div class="profile" role="group" aria-label="Car profiles">
        <label for="dyno-profile">Vehicle profile</label>
        <div class="group">
          <select id="dyno-profile" aria-label="Vehicle profile" title={profile.name} value={car} onchange={e=>choose(Number(e.currentTarget.value))}>
            {#each cars as item,i}<option value={i}>{item.name}</option>{/each}
          </select>
          <button class="folder" aria-label="Car XML…" title="Open vehicle profile XML…" onclick={() => profileInput.click()}>
            <i aria-hidden="true" style="--icon:url(/icons/open.svg)"></i>
          </button>
          <input hidden type="file" accept=".xml" bind:this={profileInput} onchange={() => load(profileInput,"profiles")}/>
        </div>
      </div>
      <label>Gear <input type="number" list="gears" step="any" title="Gear ratio" bind:value={settings.gear_ratio}/></label>
      <datalist id="gears">{#each profile.gear_ratios as gear}<option value={gear}></option>{/each}</datalist>
      <label>Smoothing
        <select bind:value={settings.order}>
          {#each smoothingOrders as order}<option value={order}>{order}</option>{/each}
        </select>
      </label>
    </div>
    {#if settings.order > 13 || (run?.order ?? 0) > 13}
      <p role="status">Sparse pulls can distort power and torque peaks at high orders, especially 17–19. Compare with order 9.</p>
    {:else if settings.order < 5}
      <p role="status">Low orders can flatten peaks. Check the fit against a longer pull.</p>
    {/if}
    <div class="fields" role="group" aria-label="Pull limits">
      <label>Throttle min % <input type="number" min="0" max="100" step="any" bind:value={settings.tps_min}/></label>
      <label>Min rpm <input type="number" bind:value={settings.rpm_min}/></label>
      <label>Max rpm <input type="number" bind:value={settings.rpm_max}/></label>
    </div>
    <details><summary>Vehicle and environment</summary>
        <div class="parameters">
          <label>Mass lb <input type="number" step="any" bind:value={profile.car_mass_lb}/></label>
          <label>Extra lb <input type="number" step="any" bind:value={settings.delta_mass_lb}/></label>
          <label>Final drive <input type="number" step="any" bind:value={profile.final_ratio}/></label>
          <label>Width mm <input type="number" bind:value={profile.tire_width_mm}/></label>
          <label>Aspect % <input type="number" bind:value={profile.tire_aspect_pct}/></label>
          <label>Wheel in <input type="number" step="any" bind:value={profile.wheel_size_in}/></label>
          <label>Rolling coefficient <input type="number" step="any" bind:value={profile.roll_coeff}/></label>
          <label>Drag coefficient <input type="number" step="any" bind:value={profile.drag_coeff}/></label>
          <label>Area ft² <input type="number" step="any" bind:value={profile.frontal_area_ft2}/></label>
          <label>Air °C <input type="number" step="any" bind:value={settings.air_temp_c}/></label>
          <label>Humidity % <input type="number" step="any" bind:value={settings.humidity_pct}/></label>
          <label>Elevation ft <input type="number" step="any" bind:value={settings.elevation_ft}/></label>
        </div>
    </details>
  {/if}
  <div class="row">
    <div class="group" role="group" aria-label="Calculation">
      <button class:primary={!!csv || !!selection} disabled={!csv&&!selection} onclick={()=>perform(calculate)}>Calculate</button>
      <select aria-label="Dyno output units" value={units} onchange={e=>changeUnits(e.currentTarget.value as Units)}>
        <option>Imperial</option><option>Metric</option>
      </select>
    </div>
    {#if !selection && source}<span class="source copyable" title={source}>{source}</span>{/if}
    {#if !timing}
      <div class="group files">
        <div role="group" aria-label="Run files">
          <button popovertarget="dyno-runs">Runs {@render chevron()}</button>
          <input hidden type="file" accept=".dyno" bind:this={runInput} onchange={() => load(runInput,"open")}/>
          <svelte:element this={popoverTag} popover="auto" id="dyno-runs" bind:this={runMenu} aria-label="Runs">
            <button popovertarget="dyno-runs" popovertargetaction="hide" onclick={() => runInput.click()}>
              <i aria-hidden="true" style="--icon:url(/icons/open.svg)"></i>Open run…
            </button>
            <button disabled={!run} onclick={save}
              title="Save the displayed calculation to temporary files. Export to keep it.">
              <i aria-hidden="true" style="--icon:url(/icons/save.svg)"></i>Save run
            </button>
          </svelte:element>
        </div>
        <div role="group" aria-label="Reference run">
          <button popovertarget="dyno-reference">Reference {@render chevron()}</button>
          <input hidden aria-label="Reference Dyno run" type="file" accept=".dyno" bind:this={referenceInput} onchange={()=>load(referenceInput,"reference")}/>
          <svelte:element this={popoverTag} popover="auto" id="dyno-reference" bind:this={referenceMenu} aria-label="Reference">
            <button popovertarget="dyno-reference" popovertargetaction="hide" disabled={!run}
              onclick={()=>{reference=run;referenceLabel=provenance;}}>Set as reference</button>
            <button popovertarget="dyno-reference" popovertargetaction="hide" onclick={()=>referenceInput.click()}>Load reference…</button>
            {#if reference}
              <button onclick={()=>{hidePanel(referenceMenu);reference=undefined;}}>Clear reference</button>
            {/if}
          </svelte:element>
        </div>
      </div>
    {/if}
  </div>
</fieldset>
{#if reference && !run && !timing}<p class="copyable">Reference · {referenceLabel}</p>{/if}
{#if busy}<p role="status">Processing dyno data…</p>{/if}
{#if error}<p role="alert" class="failed">{error} {last ? "Showing the previous result." : ""}</p>{/if}
{#if stale}<p class="incomplete" role="status">Inputs changed. Showing the last calculation. Calculate again to update it.</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
{#if timing && timer}
  <p class="copyable">Elapsed time · {timed} · start {differenceLabel(timer.start_ms/1000,3)} s</p>
  {#if timer.csv_warning}<p class="incomplete" role="status">{timer.csv_warning}</p>{/if}
  <p>Sample-based times · {timer.readings} readings · first recorded crossing
    {#if timer.missing} · {timer.missing} speed readings missing{/if}
  </p>
  {#if timer.start_mph!==0}<p>Rolling start at {differenceLabel(timer.start_mph,1)} mph. This interval has no standing start. Distances are relative to its first reading.</p>{/if}
  {#if timer.start_mph!==0 || timer.missing || timer.zero_to_sixty_s==null || !timer.splits[1320]}
    <p class="incomplete">Incomplete launch · {timer.start_mph>=60?"Already at or above 60 mph.":timer.zero_to_sixty_s==null && timer.rolling_to_sixty_s==null?"No 60 mph crossing.":""}
      {timer.splits[1320]?"":"Quarter mile not reached."}
    </p>
  {:else}
    <p>Recorded from a standing start through 60 mph and 1,320 ft.</p>
  {/if}
  <table><thead><tr><th>Split</th><th>Elapsed</th><th>Speed ({metric?"km/h":"mph"})</th></tr></thead>
    <tbody>
      {#if timer.rolling_to_sixty_s!=null}<tr><td>{differenceLabel(timer.start_mph,1)}–60 mph</td><td>{differenceLabel(timer.rolling_to_sixty_s,2)} s</td><td>—</td></tr>{/if}
      <tr><td>0–60 mph</td><td>{timer.zero_to_sixty_s == null ? "—" : differenceLabel(timer.zero_to_sixty_s,2)+" s"}</td><td>—</td></tr>
      {#each [60,330,660,1000,1320] as ft}
        {@const split = timer.splits[ft]}
        <tr><td>{ft} ft</td><td>{split ? differenceLabel(split[0],2)+" s" : "—"}</td>
          <td>{split ? differenceLabel(split[1]*(metric ? 1.609344 : 1),1)+(metric ? " km/h" : " mph") : "—"}</td></tr>
      {/each}
    </tbody>
  </table>
{:else if !timing && run}
  <p class="copyable">{provenance} · order {run.order}</p>
  {#if run.csv_warning}<p class="incomplete" role="status">{run.csv_warning} · Review gaps before comparing runs.</p>{/if}
  <DynoGraph {run} {reference} label={referenceLabel}/>
{:else if !capture && !busy && !error}
  <div class="empty">
    <strong>{csv || selection ? "Ready to calculate" : canStart ? "Start capture or load a log" : available ? "Load a log or connect a source" : "Load a log or select "+required.join(" and ")+" in Channels"}</strong>
    <span>{timing ? "Check the speed unit if the log does not specify one." : "Use a single-gear pull and verify the vehicle profile before interpreting estimates."}</span>
  </div>
{/if}

<style>
  fieldset {
    flex:none;border:none;margin:0;padding:var(--space-2) var(--view-pad);
    background:var(--panel);min-width:0;container:dyno / inline-size
  }
  fieldset > * + * {margin-top:var(--space-2)}
  .row,.group,label {display:flex;flex-wrap:wrap;align-items:center;min-width:0;gap:var(--space-1)}
  .row {column-gap:var(--space-3);justify-content:space-between}
  .group {column-gap:var(--space-2)}
  .source {flex:1;min-width:5em;color:var(--dim);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .capture {flex:none;padding:var(--space-2) var(--view-pad);background:var(--bar)}
  .capture [role=status] {flex:1 1 18em}
  .capture .count {font-family:var(--mono);font-variant-numeric:tabular-nums;color:var(--text)}
  .empty {display:grid;flex:1;place-content:center;text-align:center;gap:var(--space-2);padding:var(--space-4)}
  .empty strong {font-size:1.1em}
  label,.empty span,.capture span,p:not(.failed) {color:var(--dim);overflow-wrap:anywhere}
  p {flex:none;margin:var(--space-2) var(--view-pad) 0}
  fieldset p {margin-inline:0}
  p.incomplete[role=status],p.incomplete {color:var(--warn)}
  button,select,summary,input[type=number] {min-height:var(--control-sm)}
  button,select {padding:0 var(--space-2)}
  select {min-width:0;max-width:100%;color:var(--text)}
  input[type=number] {
    width:100%;min-width:0;color:var(--text);background:var(--bg);
    font-size:inherit;padding:0 var(--space-1);border:1px solid var(--input-line);border-radius:var(--radius)
  }
  .short {display:none}
  .fields {display:grid;grid-template-columns:1.6fr 1fr 1fr;gap:var(--space-3)}
  .fields>label,.profile,.parameters label {display:grid;align-content:end;gap:var(--space-1);min-width:0}
  .profile .group {flex-wrap:nowrap;gap:var(--space-1)}
  .profile select {flex:1;text-overflow:ellipsis}
  .folder {flex:none;width:var(--control-sm);padding:0}
  i {width:var(--icon-md);height:var(--icon-md);background:currentColor;mask:var(--icon) center/contain no-repeat}
  summary {width:fit-content;padding-block:var(--space-1);color:var(--text);line-height:1.5}
  summary:hover {color:var(--link)}
  .parameters {
    display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,13em),1fr));
    gap:var(--space-2) var(--space-3);padding-block:var(--space-2)
  }
  .files [role=group]:has(:is(:popover-open,:global([open])))>button {border-color:var(--focus)}
  .files [popovertarget="dyno-runs"]:not([popovertargetaction]) {anchor-name:--runs}
  .files [popovertarget="dyno-reference"]:not([popovertargetaction]) {anchor-name:--reference}
  #dyno-runs {position-anchor:--runs}
  #dyno-reference {position-anchor:--reference}
  [popover]:is(:popover-open,:global([open])) {
    display:grid;position:fixed;margin:0;inset:var(--space-4) var(--space-4) auto auto;
    top:calc(anchor(bottom) + var(--space-1));right:anchor(right);position-try-fallbacks:flip-block;
    min-width:12em;max-height:calc(100dvh - var(--space-4));overflow:auto;
    background:var(--panel);color:var(--text);padding:var(--space-1);
    border:1px solid var(--line);border-radius:var(--radius)
  }
  [popover] button {justify-content:flex-start;background:transparent;border-color:transparent}
  [popover] button:enabled:hover {background:var(--hover)}
  @container dyno (width < 43em) {
    .sources {column-gap:var(--space-1)}
    .sources .full {display:none}
    .short {display:inline}
  }
  @container logger (height < 54em) {
    fieldset > * + * {margin-top:var(--space-1)}
    @container dyno (width >= 43em) {
      .fields>label,.profile {grid-template-columns:5.6em minmax(0,1fr);align-items:center}
      .fields>label:first-child,.profile {grid-template-columns:7em minmax(0,1fr)}
    }
  }
  table {width:100%;margin-block:var(--space-2);font-variant-numeric:tabular-nums}
  th {font-family:var(--ui)}
  td {user-select:text;padding-inline:var(--space-2)}
</style>
