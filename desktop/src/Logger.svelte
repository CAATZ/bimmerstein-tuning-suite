<script lang="ts">
  import {hidePanel,openPopover,popoverTag} from "./popovers";
  import { graphTheme,setTheme, type Appearance } from "./theme";
  import { onMount, tick } from "svelte";
  import GridMenu from "./GridMenu.svelte";
  import Afr from "./Afr.svelte";
  import Dyno from "./Dyno.svelte";
  import Shortcuts from "./Shortcuts.svelte";
  let help=$state<HTMLDialogElement>()!;
  import Corrections from "./Corrections.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { series, styles, type Entry, type Gauge,type AnalysisTarget,type AnalysisSelection, type Row, type View } from "./logger";
  import {channelColor,cycle,gaugeStyle,defaultDashboard,type Dashboard} from "./logger";
  import Instrument from "./Instrument.svelte";
  import Review from "./Review.svelte";
  import LiveConnection from "./LiveConnection.svelte";

  let view = $state.raw<View>();
  const demoLabel="Demo · Simulated data";
  const idle=$derived(view?.source==="No source");
  const demo=$derived(view?.source===demoLabel);
  const replay=$derived(view?.source==="DS2 replay");
  const simulation=$derived(view?.source==="DS2 simulation");
  const playback=$derived(view?.total!=null);
  let pending = $state(false);
  let failure = $state("");
  const destinations=[
    {key:"livedata",heading:"Data",tab:"Diagnostics"},
    {key:"graph",heading:"Review",tab:"Review"},
    {key:"dash",heading:"Gauges",tab:"Instruments"}
  ] as const;
  const tabs={Data:"Diagnostics",Graph:"Review",Dashboard:"Instruments",Dyno:"Dyno",MAF:"MAF",Injector:"Injector",AFR:"AFR"};
  let tab = $state<keyof typeof tabs>("Data");
  let outputs = $state<string[]>([]);
  let output = $state("");
  let exported = $state("");
  const temporary = $derived(!!output && !/[\\/]/.test(output));
  let filter = $state("");
  let width=$state(window.innerWidth),height=$state(window.innerHeight),uiScale=$state(1);
  const small=$derived(width<960*uiScale || height<480*uiScale);
  let connection=$state<ReturnType<typeof LiveConnection>>()!;
  let sourceMenu=$state<HTMLElement>()!;
  let selectionDock=$state(true),selectionOverlay=$state(false);
  const showSelection=$derived(!idle && (small?selectionOverlay:selectionDock));
  let selectionButton=$state<HTMLButtonElement>(),channelFilter=$state<HTMLInputElement>();
  let selectionOpener:HTMLElement|undefined;
  async function toggleSelection(){
    if(idle)return;
    if(!small){selectionDock=!selectionDock;return;}
    selectionOverlay=!selectionOverlay;
    if(selectionOverlay){
      const opener=document.activeElement;
      selectionOpener=opener instanceof HTMLElement && opener!==document.body?opener:selectionButton;
      await tick();
      channelFilter?.focus();
    }else{
      await tick();
      selectionOpener?.focus();
      if(document.activeElement!==selectionOpener)selectionButton?.focus();
      selectionOpener=undefined;
    }
  }
  let speed = $state(1);
  let name = $state("");
  let absolute = $state(false);
  let trigger = $state("");
  let threshold = $state<number | undefined>(0.5),triggerBelow=$state(false);
  const triggerUnits=$derived(trigger && view?.rows.find(row=>row.id===trigger)?.units);
  let layout=$state.raw<Dashboard>(defaultDashboard);
  let favoritesOnly=$state(false),selectedOnly=$state(false);
  let moving=$state(""),over=$state("");
  const favorites=$derived(new Set(layout.favorites));
  let csvName=$state("");
  let csvFileName="";
  let csvFile = $state<HTMLInputElement>()!;
  let profileFile = $state<HTMLInputElement>()!;
  let replayFiles = $state<HTMLInputElement>()!;
  let review=$state<ReturnType<typeof Review>>();
  let selectedInterval=$state.raw<AnalysisSelection>();
  // Dyno can replace its input with a capture while another analysis still uses the range.
  let useDynoInterval=$state(false);
  const dynoInterval=$derived(useDynoInterval ? selectedInterval : undefined);
  let tones=$state.raw(graphTheme());
  let gaugeStyles = $state.raw(new Map<string, Gauge["style"]>());
  let thresholds = $state.raw(new Map<string, Gauge["threshold"]>());
  let editing = $state("");
  let below = $state(false);
  let menu: ReturnType<typeof GridMenu>;
  let menuTarget: HTMLElement;
  let refreshBusy = false;
  let overlay: BroadcastChannel | undefined;
  let generation = 0;
  let entries = $derived(new Map(view?.entries.map(e => [e.id, e])));
  let rows = $derived(view?.rows.filter(row =>
    (!favoritesOnly||favorites.has(row.id)) && (!selectedOnly||entries.has(row.id)) &&
    (row.name + " " + row.id+" "+row.units).toLowerCase().includes(filter.trim().toLowerCase())) ?? []);
  let visible = $derived.by(() => {
    if (!view || (tab !== "Data" && tab !== "Dashboard")) return [];
    const source = view;
    const field = tab === "Data" ? "livedata" : "dash";
    const selected = new Set(source.entries.filter(e => e[field]).map(e => e.id));
    return source.rows.flatMap((row, index) => {
      if (!selected.has(row.id)) return [];
      const trend = field === "dash" && representation(row) === "Trend";
      return [series(row, index, source, field, trend)];
    });
  });
  const ordered=$derived.by(()=>{
    if(!layout.order.length)return visible;
    const slots=new Map(layout.order.map((id,i)=>[id,i]));
    return [...visible].sort((a,b)=>(slots.get(a.id)??Infinity)-(slots.get(b.id)??Infinity));
  });
  function representation(row:Row){return gaugeStyles.get(row.id)??gaugeStyle(row,layout.preset);}
  function sizeOf(row:Row,i:number){
    if(layout.preset==="Compact")return "Compact";
    return layout.sizes[row.id]||(layout.preset==="Cockpit"&&i===0?"Featured":"Standard");
  }
  async function saveLayout(patch:Partial<Dashboard>){
    const previous=layout;
    layout={...layout,...patch};
    try{await invoke("dashboard",{layout});}
    catch(e){failure=String(e);layout=previous;}
  }
  function move(id:string,dest:string){
    const order=ordered.map(r=>r.id);
    const i=order.indexOf(id),j=order.indexOf(dest);
    if(i===j||i<0||j<0)return;
    order.splice(i,1);
    order.splice(j,0,id);
    void saveLayout({order:[...order,...layout.order.filter(c=>!order.includes(c))]});
  }
  function drag(e:PointerEvent,id:string){
    if(e.button!==0)return;
    const handle=e.currentTarget as HTMLButtonElement;
    handle.setPointerCapture(e.pointerId);
    moving=id;
    handle.onpointermove=ev=>{
      over=document.elementFromPoint(ev.clientX,ev.clientY)?.closest<HTMLElement>("[data-channel]")?.dataset.channel||"";
    };
    handle.onpointerup=()=>move(id,over);
    handle.onlostpointercapture=()=>{moving=over="";handle.onpointerup=handle.onpointermove=null;};
  }
  function moveKey(e:KeyboardEvent,id:string,i:number){
    if(!["ArrowUp","ArrowDown","ArrowLeft","ArrowRight"].includes(e.key))return;
    e.preventDefault();
    move(id,ordered[i+(/Up|Left/.test(e.key)?-1:1)]?.id??"");
  }
  function duration(ms:number){
    const sec=Math.floor(ms/1000);
    return Math.floor(sec/60)+":"+String(sec%60).padStart(2,"0")+"."+Math.floor(ms%1000/100);
  }
  let active = $derived(view?.recording || view?.armed);
  const capturing=$derived(!!view?.capture);
  let locked = $derived(active || capturing || view?.playing || view?.connecting || pending);
  let ready = $derived(view?.connected && !view.ended && (view.armed || view.rows.some(r=>!r.problem && entries.has(r.id))));
  const invalidThreshold = $derived(!!trigger && !Number.isFinite(threshold));
  let canLog = $derived(!pending && ((ready && !invalidThreshold) || active));
  const recordAction=$derived(active?"Stop Logging":trigger?"Arm Logging":demo?"Record demo":
    simulation?"Record simulation":replay?"Record replay":playback?"Record playback":"Start File Logging");
  // Defer analysis panels until first use, then preserve their fields on tab changes.
  let visited=$state<string[]>([]);
  function switchTab(name:typeof tab){
    if(!visited.includes(name))visited.push(name);
    tab=name;
    editing="";
    selectionOverlay=false;
  }
  function analyze(target:AnalysisTarget,selection:AnalysisSelection){
    if(target==="Dyno" && capturing){
      switchTab("Dyno");
      failure="Stop or cancel capture before analyzing a different interval.";
      return;
    }
    selectedInterval=selection;
    useDynoInterval=true;
    switchTab(target);
  }

  async function captureCommand(type:string, payload?:object){
    await command(type,payload);
    return view?.capture_csv;
  }

  async function command(type: string, payload: object = {}) {
    const refresh = type === "status";
    if (refresh && (pending || refreshBusy)) return;
    if (refresh) refreshBusy = true;
    else { pending = true; failure = ""; }
    const ticket = ++generation;
    try {
      const action = refresh && view ? {type:"refresh", since:view.count} : {type, ...payload};
      const next = await invoke<View>("logger", {action});
      if (ticket !== generation) return;
      if (view && next.samples.length < next.retained) {
        const keep = next.retained - next.samples.length;
        next.samples = view.samples.slice(-keep).concat(next.samples);
      }
      const changedSource = ["loadCsv","loadScript","demo","openLive","closeSource"].includes(type);
      const restart = changedSource || type==="connect"
        || (view?.connecting === true && next.connected);
      let rebuild = restart;
      if (view && (type === "select" || type === "openProfile")) {
        const channels = next.entries.filter(e => e.graph);
        const previous = new Map(view.entries.filter(e => e.graph).map(e=>[e.id,e.units]));
        rebuild = channels.length !== previous.size || channels.some(e=>previous.get(e.id)!==e.units);
      }
      if(next.source==="Synthetic replay")next.source=demoLabel;
      if (restart && sourceMenu?.matches(openPopover)) hidePanel(sourceMenu);
      if (rebuild) review?.reset(next,restart);
      if (restart || view?.session!==next.session) selectedInterval=undefined;
      if(changedSource)csvName=type==="loadCsv"?csvFileName:"";
      if(csvName && next.source==="CSV playback")next.source+=" · "+csvName;
      if (changedSource) {
        selectionOverlay=false;
        trigger = ""; threshold=.5; filter = ""; editing = "";triggerBelow=false;favoritesOnly=selectedOnly=false;
      }
      if (!view || rebuild || type === "select" || type === "openProfile") {
        await gaugeWarnings();
        if (ticket !== generation) return;
        if (!next.entries.some(e => e.dash && "#"+e.id+"-"+e.units === editing)) editing = "";
      }
      for (const file of next.outputs.slice(view?.outputs.length ?? 0)) {
        outputs.unshift(file);
        output = file;
        exported = "";
      }
      // Keep live readings fresh and clear them once when playback stops.
      if (Object.keys(next.overlay).length || (view && Object.keys(view.overlay).length)) {
        overlay?.postMessage(next.overlay);
      }
      if(next.trigger){
        trigger=next.trigger[0];
        threshold=next.trigger[1].value;
        triggerBelow=next.trigger[1].below;
      }else if(trigger && !invalidThreshold && view && !restart){
        const units=view.rows.find(r=>r.id===trigger)?.units;
        if(units!==next.rows.find(r=>r.id===trigger)?.units){
          try{
            const limit=await invoke<Gauge["threshold"]>("display_threshold",{id:trigger,warning:{units,value:threshold,below:triggerBelow}});
            if(ticket!==generation)return;
            threshold=limit.value;
            triggerBelow=limit.below;
          }catch(e){failure=String(e);trigger="";}
        }
      }
      if(!view && next.capture)switchTab("Dyno");
      view = next;
      if (!next.rows.some(row => row.id === trigger && !row.problem)) trigger = "";
    } catch (error) {
      overlay?.postMessage({});
      if(type==="record" || type==="disconnect" || type==="closeSource"){
        // A start or flush failure can change recording state even on rejection.
        pending=false;
        await command("status");
        if(view?.recording_error)return;
      }
      failure = String(error);
    } finally {
      if (refresh) refreshBusy = false;
      else pending = false;
    }
  }

  onMount(() => {
    const themes=new BroadcastChannel("editor-theme");
    let theme: Appearance | undefined;
    const system=matchMedia("(prefers-color-scheme:light)");
    const refresh=()=>{if(theme){setTheme(theme);uiScale=theme.uiSize/100;}tones=graphTheme();};
    system.addEventListener("change",refresh);
    themes.onmessage=e=>{theme=e.data;refresh();};
    void invoke<[Appearance,boolean]>("preferences").then(([settings])=>{theme??=settings;refresh();}).catch(e=>failure=String(e));
    overlay = new BroadcastChannel("logger-overlay");
    void invoke<Dashboard>("dashboard").then(saved=>{
      layout={...saved,preset:["Matrix","Cockpit","Compact"].includes(saved.preset)?saved.preset:"Cockpit"};
    }).catch(e=>failure=String(e));
    void updateStyles().then(() => command("status"));
    const timer = setInterval(() => { if (view?.playing || view?.connecting) void command("status"); }, 200);
    const closeError = async (event: Event) => {
      await command("status");
      failure=(event as CustomEvent<string>).detail;
    };
    window.addEventListener("logger-close-error",closeError);
    const clear = () => overlay?.postMessage({});
    window.addEventListener("pagehide", clear);
    return () => {
      window.removeEventListener("pagehide",clear);
      window.removeEventListener("logger-close-error",closeError);
      clearInterval(timer);
      clear();
      themes.close();system.removeEventListener("change",refresh);
      overlay?.close();
      overlay=undefined;
    };
  });

  function select(row: Row, patch?: Partial<Entry>) {
    const next = new Map(entries);
    if (patch) next.set(row.id, {id:row.id, units:row.units, livedata:true, graph:true, dash:true, ...next.get(row.id), ...patch});
    else next.delete(row.id);
    void command("select", { entries: [...next.values()] });
  }

  function toggleLogging() {
    if (!canLog) return;
    if (active) void command("stop");
    else void command("record", {name, absolute, trigger: trigger || null, threshold:trigger?threshold:0,below:triggerBelow});
  }

  function finishSettings(){
    document.querySelector<HTMLButtonElement>(".gauge.open .gauge-head [aria-expanded]")?.focus({preventScroll:true});
    editing="";
  }
  function shortcut(e: KeyboardEvent) {
    if(e.key==="Escape" && !e.defaultPrevented && !document.querySelector("dialog[open], [role=menu], "+openPopover)){
      if(small && selectionOverlay){
        e.preventDefault();
        void toggleSelection();
      }else if(editing)finishSettings();
      return;
    }
    if (!view || e.defaultPrevented || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey ||
        !["F1", "F9", "F11", "F12"].includes(e.key)) return;
    e.preventDefault();
    if (e.repeat || document.querySelector("dialog[open], [role=menu], #recording-options"+openPopover)) return;
    switch (e.key) {
      case "F1": toggleLogging(); break;
      case "F9":
        if (!pending && !active && !capturing && entries.size) void command("select", {entries: []});
        break;
      case "F11": toggleSelection(); break;
      case "F12": {
        const next = new Map(gaugeStyles);
        for (const entry of view.entries) {
          if (!entry.dash) continue;
          const current = gaugeStyles.get(entry.id) ?? cycle[0];
          next.set(entry.id,cycle[(cycle.findIndex(name=>name===current)+1)%cycle.length]);
        }
        if (view.entries.some(entry => entry.dash)) void updateStyles(next);
      }
    }
  }

  async function open(input: HTMLInputElement, kind: "loadCsv" | "loadScript" | "openProfile") {
    const files = [...(input.files ?? [])];
    input.value = "";
    if (!files.length) return;
    try {
      if (kind === "loadScript") {
        const def = files.find(file => file.name.toLowerCase().endsWith(".xml"));
        const script = files.find(file => file.name.toLowerCase().endsWith(".json"));
        if (!def || !script || files.length !== 2) throw Error("Choose both the DS2 definition XML and replay JSON.");
        await command(kind, {xml:await def.text(), json:await script.text()});
      } else {
        if(kind==="loadCsv")csvFileName=files[0].name;
        await command(kind, {[kind === "loadCsv" ? "csv" : "xml"]: await files[0].text()});
      }
    } catch (error) { failure = String(error); }
  }

  async function chooseLogDirectory() {
    failure = "";
    try {
      await invoke("choose_log_directory");
    } catch (error) {
      failure = String(error);
    }
    await command("status");
  }

  async function exportFile() {
    try {
      const name=output;
      const saved=await invoke<string|null>("export_recording",{name});
      if(saved && name===output)exported=saved;
    } catch (error) { failure = String(error); }
  }

  // Style belongs to the channel, independent of profile, display units and warning.
  async function updateStyles(next?: Map<string, Gauge["style"]>) {
    const previous = gaugeStyles;
    if (next) gaugeStyles = next;
    try {
      const saved = await invoke<Record<string,Gauge["style"]>>("gauge_styles", {
        styles: next && Object.fromEntries(next),
      });
      if (!next) gaugeStyles = new Map(Object.entries(saved));
    } catch (error) {
      if (gaugeStyles === next) gaugeStyles = previous;
      failure = String(error);
    }
  }

  // The host stores each limit in the first definition unit and returns display units.
  async function gaugeWarnings(id?: string, warning?: Gauge["threshold"]) {
    try {
      const limits = await invoke<Record<string, Gauge["threshold"]>>("gauge_warnings", {id,warning});
      thresholds = new Map(Object.entries(limits));
    } catch (error) { failure = String(error); }
  }

  function configure(key: string, low = false) {
    editing = key;
    below = low;
  }

  function gaugeMenu(e: MouseEvent, key: string, id: string) {
    if (e.target instanceof HTMLInputElement) return;
    e.preventDefault();
    const gauge = e.currentTarget as HTMLElement;
    menuTarget = gauge.querySelector("button")!;
    async function edit(low?: boolean) {
      configure(key,low ?? thresholds.get(id)?.below);
      await tick();
      gauge.querySelector<HTMLElement>(low===undefined ? "select" : "input")?.focus();
    }
    menu.open(e.clientX,e.clientY,[
      {name:"Gauge style…", run:()=>edit()},
      {name:"Warn above…", run:()=>edit(false)},
      {name:"Warn below…", run:()=>edit(true)},
      {name:"Clear warning", disabled:!thresholds.has(id), run:()=>{ void gaugeWarnings(id); menuTarget.focus(); }},
      {name:"Reset min/max", disabled:pending, run:()=>{ void command("resetMinMax",{gauge:id}); menuTarget.focus(); }},
    ]);
  }
</script>

{#snippet channelLabel(row:Row,problem?:string|null)}
  {@const name=row.name.trim()||row.id}
  {@const id=name===row.id?"":row.id}
  {name}
  {#if id || problem}<small>{[id,problem].filter(Boolean).join(" · ")}</small>{/if}
{/snippet}

<svelte:window onkeydown={shortcut} bind:innerWidth={width} bind:innerHeight={height}/>
{#snippet mainSources()}
  <button class:primary={idle} disabled={locked} onclick={()=>{
    if(sourceMenu.matches(openPopover))hidePanel(sourceMenu);
    connection.open();
  }}>Connect…</button>
  <button disabled={locked} aria-label="Open recorded log…" title="Open a recorded CSV for playback" onclick={()=>csvFile.click()}>
    <i aria-hidden="true" style="--icon:url(/icons/open.svg)"></i>{idle?"Open log…":"Open recorded log…"}
  </button>
{/snippet}
{#snippet polling(mode:string)}
  <label>Polling
    <select value={mode} disabled={pending || active || capturing || view?.connecting} onchange={e => command("poll", {mode:e.currentTarget.value})}>
      <option value="auto">Auto</option><option value="batch">Fast batch</option><option value="memory">Compatible</option>
    </select>
  </label>
{/snippet}
{#if !view && !failure}
  <div class="empty" role="status">Loading Logger…</div>
{/if}
<div class="logger" class:small data-testid="logger" hidden={!view && !failure}>
  {#if view}
    {@const directory=view.log_dir ?? "Temporary session folder"}
    <LiveConnection bind:this={connection} connect={options=>command("openLive",options)}/>
    <input hidden type="file" accept=".xml,.json" multiple bind:this={replayFiles} onchange={() => open(replayFiles,"loadScript")}/>
    <input hidden type="file" accept=".csv" data-testid="open-csv" bind:this={csvFile} onchange={() => open(csvFile,"loadCsv")}/>
    <div class="transport">
    <div class="strip source">
      {#if idle}{@render mainSources()}{/if}
      <button class="source-picker" class:identity={!idle} class:live={view.source==="Live DS2" && view.connected}
        aria-label={idle?"More sources":"Choose source"} aria-describedby={idle?undefined:"logger-source"}
        title={idle?"Demo data and diagnostic replay":view.source+" · choose source"} popovertarget="sources">
        {#if idle}More sources
        {:else if playback && csvName}CSV <span><bdi dir="ltr">{csvName}</bdi></span>
        {:else}<span><bdi dir="ltr">{demo && small?"Demo":view.source}</bdi></span>{/if}
        <svg aria-hidden="true" width="12" height="12" viewBox="0 0 16 16"><path d="m3 6 5 5 5-5" fill="none" stroke="currentColor" stroke-width="2"/></svg>
      </button>
      <svelte:element this={popoverTag} id="sources" bind:this={sourceMenu} popover="auto" role="group" aria-label="Logger sources">
        {#if locked}
          <small>{capturing?"Finish the capture":active?"Stop file logging":view.connecting?"Cancel the connection":"Pause"} to change source.</small>
        {/if}
        {#if !idle}{@render mainSources()}{/if}
        {#if !demo}
          <button disabled={locked} class="choice" aria-label="Demo data" onclick={() => command("demo")}>
            Demo data<small>Six simulated channels, no vehicle needed</small>
          </button>
        {/if}
        <button disabled={locked} class="choice" aria-label="Replay diagnostic session…" onclick={() => replayFiles.click()}>
          Replay diagnostic session…<small>Open a DS2 definition and scripted replies</small>
        </button>
        {#if (view.port || replay) && small}{@render polling(view.mode)}{/if}
        {#if (playback || replay) && view.connected && !view.ended && !capturing}
          <button disabled={pending} class="choice" aria-label="Stop replay" onclick={()=>{hidePanel(sourceMenu);void command("disconnect");}}>
            Stop replay<small>Keep the last readings and allow a restart</small>
          </button>
        {/if}
      </svelte:element>
      {#if !idle}
        <span class="divider"></span>
        {#if view.connected && !view.ended}
          <button class="play" disabled={pending || !ready} onclick={() => view?.playing ? command("pause") : command("play",{speed})}>{view.playing ? "Pause" : view.port ? "Resume" : "Play"}</button>
          {#if !view.port}
            <button disabled={pending || !ready || view.playing} title="Advance one sample" onclick={() => command("step")}>Step</button>
            <select aria-label="Playback speed" bind:value={speed} disabled={view.playing}>
              {#each [0.25, 0.5, 1, 2, 4] as rate}<option value={rate}>{rate}×</option>{/each}
            </select>
          {/if}
          {#if (view.port || replay) && !small}{@render polling(view.mode)}{/if}
        {/if}
        {#if demo}
          <button disabled={pending || capturing} title="Stop simulated data and return to source selection" onclick={()=>command("closeSource")}>End demo</button>
        {:else if view.port}
          {#if view.connecting || view.connected}
            <button class:destructive={!view.connecting} disabled={pending} onclick={()=>command("disconnect")}>{view.connecting?"Cancel":"Disconnect"}</button>
          {:else}
            <button disabled={pending || capturing} onclick={()=>command("connect")}>Reconnect</button>
          {/if}
        {:else if capturing}
          <button disabled={pending} onclick={()=>command("disconnect")}>Stop replay</button>
        {:else}
          {#if !view.connected || view.ended}
            <button disabled={pending} onclick={()=>command("connect")}>Restart replay</button>
          {/if}
          <button disabled={pending} onclick={()=>command("closeSource")}>{playback?"Close log":"Close replay"}</button>
        {/if}
      {/if}
    </div>
      <button class="channels" disabled={idle} bind:this={selectionButton} aria-expanded={showSelection} aria-controls="selection-dock" aria-keyshortcuts="F11"
        title={showSelection?"Hide channels (F11)":"Show channels (F11)"} onclick={toggleSelection}>
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
          <rect x="1" y="2" width="14" height="12" rx="1"/><path d="M6 2v12"/>
          <path d={showSelection?"M12 6l-2 2 2 2":"M9 6l2 2-2 2"}/>
        </svg>
        Channels
      </button>
      <button title="Logger shortcuts and help" aria-label="Logger help" onclick={()=>help.showModal()}>?</button>
      <dialog aria-label="Logger help" bind:this={help}>
        <h2>Logger · {tabs[tab]}</h2>
        <Shortcuts logger={tab}/>
        <div class="actions"><button onclick={()=>help.close()}>Close</button></div>
      </dialog>
    </div>
    <div class="layout" class:wide={!showSelection}>
      <section class="dock" id="selection-dock" hidden={!showSelection} aria-label="Channels" aria-keyshortcuts="F9">
        <div class="strip">
          <strong title="F9 clears all channels when logging is stopped">Channels</strong>
          <button disabled={active || capturing || pending} onclick={() => profileFile.click()}>Open profile…</button>
          <button disabled={pending} onclick={() => command("saveProfile")}>Save profile</button>
          <input hidden type="file" accept=".xml" bind:this={profileFile} onchange={() => open(profileFile,"openProfile")}/>
        </div>
        <div class="filter">
          <input bind:this={channelFilter} type="search" aria-label="Filter channels" placeholder="Name, ID or unit" bind:value={filter}/>
          <button aria-pressed={favoritesOnly} aria-label="Favorites" title="Favorites" onclick={()=>favoritesOnly=!favoritesOnly}>★</button>
          <button aria-pressed={selectedOnly} title="Show selected channels" onclick={()=>selectedOnly=!selectedOnly}>Selected {entries.size}</button>
        </div>
        <span id="channel-views" hidden>Poll selects channels to acquire. Data appears in Diagnostics, Review shows plots and Gauges appear in Instruments.</span>
        {#if !rows.length}
          <div class="empty" role="status">
            <strong>{view.rows.length?"No matching channels":"No channels available"}</strong>
            <span>{view.rows.length?"Change the search or turn off Favorites and Selected.":"Choose a source or open a recording."}</span>
          </div>
        {/if}
        {#each ["Parameters", "Switches"] as group}
          {@const channels=rows.filter(row => row.discrete === (group === "Switches"))}
          {#if channels.length}
          <fieldset>
            <legend>{group}</legend>
            <div class="scroll">
              <table aria-describedby="channel-views">
                <thead><tr><th title="Select channels to acquire">Poll</th><th>Parameter</th><th>Units</th>
                  {#each destinations as d}<th title={"Show in "+d.tab}>{d.heading}</th>{/each}
                </tr></thead>
                <tbody>
                  {#each channels as row (row.id)}
                    {@const entry = entries.get(row.id)}
                    <tr>
                      <td><label class="check"><input type="checkbox" aria-label={"Poll "+row.id} checked={!!entry} disabled={view.recording || capturing || pending || (!!row.problem && !entry)} onchange={e => select(row, e.currentTarget.checked ? {} : undefined)}/></label></td>
                      <td title={row.id}>
                        <button class="star" aria-label={"Favorite "+row.id} aria-pressed={favorites.has(row.id)}
                          onclick={()=>saveLayout({favorites:favorites.has(row.id)?layout.favorites.filter(id=>id!==row.id):[...layout.favorites,row.id]})}>{favorites.has(row.id)?"★":"☆"}</button>
                        {@render channelLabel(row,row.problem)}
                      </td>
                      <td>
                        {#if row.options.length > 1}
                          <select aria-label={"Units for "+row.id} value={row.units} disabled={!entry || view.recording || capturing || pending} onchange={e => select(row, {units:e.currentTarget.value})}>
                            {#each row.options as unit}<option>{unit}</option>{/each}
                          </select>
                        {:else}{row.units}{/if}
                      </td>
                      {#each destinations as {key,tab:destination}}
                        <td><label class="check"><input aria-label={destination+" "+row.id} title={"Show "+row.id+" in "+destination} type="checkbox" checked={!!entry?.[key]} disabled={!entry || pending} onchange={e => select(row, {[key]:e.currentTarget.checked})}/></label></td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </fieldset>
          {/if}
        {/each}
      </section>
      <section class="display" aria-label="Logger views" onfocusin={()=>selectionOverlay=false}>
        <div class="switcher">
          {#each Object.entries(tabs) as [key,title]}
            <button {title} aria-pressed={tab === key} onclick={() => switchTab(key as typeof tab)}>
              {title}
            </button>
          {/each}
        </div>
        <div class="pane" class:graph={tab==="Graph"}>
          <Review bind:this={review} {view} active={!idle && tab==="Graph"} theme={tones} {thresholds} {command} {analyze}/>
          {#if selectedInterval && (tab==="Dyno" ? useDynoInterval : ["AFR","MAF","Injector"].includes(tab))}
            <div class="strip">
              <strong>{selectedInterval.source} · rows {selectedInterval.interval.first+1}–{selectedInterval.interval.last+1}</strong>
              <span>{selectedInterval.fromMs}–{selectedInterval.toMs} ms</span>
              <button onclick={()=>selectedInterval=undefined}>{tab==="Dyno"?"Clear selection":"Use latest samples"}</button>
            </div>
          {/if}
          {#if visited.includes("Dyno")}
          <div class="analysis" hidden={tab !== "Dyno"}>
            <Dyno {view} {pending} {captureCommand} selection={dynoInterval}
              clearSelection={()=>useDynoInterval=false} onoutput={()=>command("status")}/>
          </div>
          {/if}
          {#if visited.includes("AFR")}
          <div hidden={idle || tab!=="AFR"}>
            <Afr {view} active={!idle && tab==="AFR"} selection={selectedInterval}/>
          </div>
          {/if}
          {#each ["MAF","Injector"].filter(name=>visited.includes(name)) as name (name)}
            <div class="analysis" hidden={idle || tab!==name}>
              <Corrections {view} selection={selectedInterval} kind={name==="MAF"?"maf":"injector"}/>
            </div>
          {/each}
          {#if idle && tab!=="Dyno"}
            <div class="empty idle" role="status">
              <i aria-hidden="true" style="--icon:url(/icons/logger.svg)"></i>
              <strong>No source connected</strong>
              <span>Connect to a vehicle or open a recorded CSV.</span>
              <span>For simulated data, choose <b>More sources → Demo data</b>.</span>
            </div>
          {:else if tab!=="Data" && tab!=="Dashboard"}
            <!-- Analysis inputs and results survive switching tabs. -->
          {:else if !visible.length}
            <div class="empty" role="status">
              <strong>{tab==="Data"?"No diagnostic channels":"No instruments selected"}</strong>
              <span>Select channels for this view in Channels (F11).</span>
              <span>Enable Poll and {tab==="Data"?"Data for Diagnostics":"Gauges for Instruments"}.</span>
            </div>
          {:else if tab === "Data"}
            <table class="readings">
              <thead><tr>
                <th>Channel</th><th>Value</th><th>Units</th><th>Min</th>
                <th aria-label="Max">
                  <button class="reset" aria-label="Reset min/max" title="Reset min/max" disabled={pending} onclick={() => command("resetMinMax")}>
                    <i aria-hidden="true" style="--icon:url(/icons/reset-view.svg)"></i>
                  </button>Max
                </th>
              </tr></thead>
              <tbody>
                {#each ordered as row (row.id)}
                  <tr style:--meter={channelColor(row.id,tones.light)}><td>{@render channelLabel(row)}</td><td data-testid={"value-"+row.id}><span class:quality={!!row.quality}>{row.quality || row.format(row.value)}</span></td>
                    <td>{row.units}</td><td>{row.format(row.min)}</td><td>{row.format(row.max)}</td></tr>
                {/each}
              </tbody>
            </table>
          {:else}
            <div class="strip presets">
              <div class="segments" role="group" aria-label="Instrument layout">
                {#each ["Cockpit","Matrix","Compact"] as preset}
                  <button aria-pressed={layout.preset===preset} onclick={()=>saveLayout({preset})}>{preset}</button>
                {/each}
              </div>
              <span>{ordered.length} {ordered.length===1?"instrument":"instruments"}</span>
            </div>
            <div class="gauges" class:cluster={layout.preset==="Cockpit" && ordered.length===6 && sizeOf(ordered[0],0)==="Featured"} aria-keyshortcuts="F12">
              {#each ordered as row,i (row.id)}
                {@const key = "#"+row.id+"-"+row.units}
                {@const style = representation(row)}
                {@const size = sizeOf(row,i)}
                {@const paired=layout.paired[row.id]}
                {@const warning = thresholds.get(row.id)}
                {@const alarm = warning && row.value !== undefined && (warning.below ? row.value < warning.value : row.value > warning.value)}
                <section class="gauge" role="group" aria-label={row.name} class:alarm data-testid={"gauge-"+row.id}
                  data-channel={row.id} data-size={size} class:moving={moving===row.id} class:drop={over===row.id && !!moving}
                  class:open={editing===key} style:--meter={channelColor(row.id,tones.light)}
                  oncontextmenu={e=>gaugeMenu(e,key,row.id)}>
                  <div class="gauge-head">
                  <button class="grip" aria-label={"Move "+row.id} title="Drag to move or use arrow keys"
                    onpointerdown={e=>drag(e,row.id)} onkeydown={e=>moveKey(e,row.id,i)}>⠿</button>
                  <button title="Configure gauge" aria-expanded={editing===key}
                    onclick={() => configure(editing===key ? "" : key, warning?.below)}>{alarm ? (warning?.below ? "Low · " : "High · ") : ""}{row.name}</button>
                  <span title={row.id}>{row.id}</span>
                  </div>
                  <Instrument {row} {style} {warning} second={paired&&style==="Dual"?ordered.find(item=>item.id===paired):undefined}/>
                  {#if editing === key}
                    <div class="settings">
                      <label>Style <select aria-label="Style" value={style} onchange={e => updateStyles(new Map(gaugeStyles).set(row.id,e.currentTarget.value as Gauge["style"]))}>
                        {#each styles as kind}<option value={kind}>{kind==="Trend"?"Trend · sparkline":kind}</option>{/each}
                      </select></label>
                      <label>Size <select aria-label="Size" value={size} onchange={e=>saveLayout({sizes:{...layout.sizes,[row.id]:e.currentTarget.value},preset:layout.preset==="Compact"?"Matrix":layout.preset})}>
                        {#each ["Standard","Compact","Featured","Wide"] as label}<option>{label}</option>{/each}
                      </select></label>
                      {#if style==="Dual"}
                        <label>Second channel
                          <select aria-label="Second channel" value={paired||""} onchange={e=>saveLayout({paired:{...layout.paired,[row.id]:e.currentTarget.value}})}>
                            <option value="">Choose…</option>
                            {#each ordered.filter(r=>r!==row) as channel}<option value={channel.id}>{channel.name} · {channel.id}</option>{/each}
                          </select>
                        </label>
                      {/if}
                      <div class="warning">
                        <label>Warn
                          <select aria-label="Warning direction" bind:value={below}>
                            <option value={false}>Above</option><option value={true}>Below</option>
                          </select>
                        </label>
                        <input type="number" step="any" aria-label={below ? "Low" : "High"}
                          value={warning?.below===below ? warning.value : undefined}
                          onchange={e => gaugeWarnings(row.id, e.currentTarget.value ? {below,value:e.currentTarget.valueAsNumber,units:row.units} : undefined)}/>
                      </div>
                      <div class="settings-actions">
                        <button disabled={pending} onclick={() => command("resetMinMax", {gauge: row.id})}>Reset min/max</button>
                        <button class="primary" onclick={finishSettings}>Done</button>
                      </div>
                    </div>
                  {/if}
                </section>
              {/each}
            </div>
          {/if}
        </div>
        <div class="recorder">
          <button class="record" class:primary={!active && (tab==="Data" || tab==="Dashboard")} class:active aria-label={recordAction}
            aria-keyshortcuts="F1" title={active?"Stop file logging (F1)":idle?"Choose a source before recording":"Save new samples from "+view.source+" to a CSV (F1)"}
            disabled={!canLog} onclick={toggleLogging}>
            {recordAction} <small>F1</small>
          </button>
          {#if view.recording_error}
            <div class="recording-error" data-testid="recording-status" role="alert">
              <strong>Recording failed</strong> · {view.recording_error}
            </div>
            <button disabled={pending} onclick={()=>command("acknowledgeRecordingError")}>Dismiss</button>
          {:else if idle}
            <span class="elapsed" data-testid="recording-status" role="status">Choose a source to record a CSV.</span>
          {:else}
          <div class="elapsed" data-testid="recording-status" role="status" aria-atomic="false" title={view.recording_path ?? view.log_dir ?? "Temporary session folder"}>
            <strong>{view.recording ? "Recording" : view.armed ? "Armed" : "Stopped"} · <span aria-live="off">{view.recorded} {view.recorded === 1 ? "row" : "rows"}</span></strong>
            {#if active && !view.playing}<span>{view.port?"Polling paused":"Waiting for playback"}</span>{/if}
            {#if !active && view.connected && !view.ended && !ready}<span>Select a Poll channel to record.</span>{:else}<span class="metric" aria-live="off">{duration(view.elapsed_ms)}</span>{/if}
            {#if invalidThreshold}<span>Enter a trigger threshold.</span>
            {:else if trigger}<span class="metric">{trigger} {triggerBelow?"≤":"≥"} {threshold} {triggerUnits ?? ""}</span>{/if}
            {#if view.waiting && (view.playing || view.recorded)}<span>Waiting for data</span>{/if}
            {#if view.recording_path || name}<span class="destination" title={view.recording_path || name}>{view.recording_path?.split(/[\\/]/).pop() || name}</span>{/if}
          </div>
          {/if}
          <button class="log-settings" popovertarget="recording-options" aria-label="Recording options" title="Recording options">
            <i aria-hidden="true" style="--icon:url(/icons/settings.svg)"></i><span>Options</span>
          </button>
        </div>
        <svelte:element this={popoverTag} id="recording-options" popover="auto" role="group" aria-label="Recording settings">
          <div class="options-heading">
            <strong>Recording options</strong>
            <button aria-label="Close recording options" popovertarget="recording-options" popovertargetaction="hide">×</button>
          </div>
          <span>Directory</span>
          <button class="directory" onclick={chooseLogDirectory} aria-label="Set Log Directory…" title={directory}>
            <span>{directory}</span><i aria-hidden="true" style="--icon:url(/icons/open.svg)"></i>
          </button>
          <label for="log-name">Name</label>
          <input id="log-name" type="text" placeholder="Log name" bind:value={name} disabled={active}/>
          <label class="absolute"><input type="checkbox" bind:checked={absolute} disabled={active}/> Absolute time</label>
          <label for="trigger-channel">Trigger</label>
          <select id="trigger-channel" aria-label="Trigger channel" bind:value={trigger} onchange={()=>{triggerBelow=false;threshold=.5;}} disabled={active || idle}>
            <option value="">Off</option>
            {#each view.rows as row}<option value={row.id} disabled={!!row.problem}>{row.id}</option>{/each}
          </select>
          {#if trigger}
            <label for="direction">Condition</label>
            <div class="threshold">
              <select id="direction" aria-label="Trigger direction" bind:value={triggerBelow} disabled={active}>
                <option value={false}>At or above</option><option value={true}>At or below</option>
              </select>
              <input aria-label="Trigger threshold" title="Trigger threshold" aria-invalid={invalidThreshold} type="number" step="any" bind:value={threshold} disabled={active}/>{triggerUnits ?? ""}
            </div>
          {/if}
        </svelte:element>
      </section>
    </div>
    <div class="strip status">
      <span class="connection" class:offline={!view.connected || view.stale} aria-live="polite" aria-atomic="true">
        <strong>{view.connecting ? "Connecting…" : !view.connected ? view.port || idle ? "Disconnected" : "Stopped" : view.ended ? "End of file" : view.stale ? "Waiting for data" : view.playing ? simulation ? "Simulated" : view.port ? "Live" : "Playing" : "Paused"}</strong>
        {#if !view.connecting && !view.connected && view.samples.length} · Last readings are stale{/if}
      </span>
      {#if !idle}
      <span id="logger-source">{view.source} {view.port ?? ""} {demo?"":view.ecu}</span>
      {#if view.port || replay}<span>{view.polling}</span>{/if}
      {#if view.rate_hz !== null}<span class="metric">{view.rate_hz.toFixed(1)} Hz</span>{/if}
      <span class="metric">{view.count}{view.total ? " / "+view.total : ""} {view.count === 1 && !view.total ? "sample" : "samples"}</span>
      {#if view.capture && tab!=="Dyno"}
        <strong>{view.capture.timing?"ET":"Dyno"} capture · {view.capture.readings} readings</strong>
      {/if}
      <span>{view.notice}</span>
      {#if view.csv_warning}<span class="csv-warning" role="status">{view.csv_warning}</span>{/if}
      {/if}
    </div>
    {#if outputs.length}
      <div class="strip path">
        <label>{temporary ? "Temporary files" : "Session files"} <select bind:value={output} title={output} onchange={() => exported=""}>
          {#each outputs as filename}<option value={filename} title={filename}>{filename.split(/[\\/]/).pop()}</option>{/each}
        </select></label>
        <button onclick={exportFile}>Export…</button>
        {#if exported}<span title={exported}>Exported · {exported}</span>
        {:else if temporary}<span>Export to keep this file after closing the editor.</span>
        {:else}<span title={output}>Saved to disk</span>{/if}
      </div>
    {/if}
  {/if}
  <GridMenu bind:this={menu} label={tabs[tab]+" commands"} back={()=>menuTarget.focus()}/>
  {#if failure || view?.error}<div class="failed" role="alert">{failure || view?.error}</div>{/if}
</div>

<style>
  .csv-warning{color:var(--warn);overflow-wrap:anywhere}
  .logger,.dock,.display { display:flex; min-height:0; min-width:0; flex-direction:column }
  .logger { height:100dvh; overflow:hidden; font-size:.95em;container:logger / size }
  .strip,.switcher,label,.warning { display:flex; gap:var(--space-2); align-items:center; flex-wrap:wrap }
  .strip,.switcher { flex:none; background:var(--bar); padding:var(--space-1) var(--space-2) }
  .readings thead th {padding-block:var(--space-1);white-space:nowrap}
  .readings .reset {width:var(--control-sm);padding:0;margin-right:var(--space-1);vertical-align:middle}
  .reset:enabled:not(:hover),.options-heading button:not(:hover){background:transparent;border-color:transparent}
  .display :global(.segments){display:inline-flex;gap:0;flex:none;white-space:nowrap}
  .display :global(.segments button){border-radius:0;padding-inline:var(--space-3)}
  .display :global(.segments button:first-child){border-radius:var(--radius) 0 0 var(--radius)}
  .display :global(.segments button:last-child){border-radius:0 var(--radius) var(--radius) 0}
  .display :global(.segments button + button){margin-left:-1px}
  .display :global(.segments button[aria-pressed=true]){z-index:1;box-shadow:inset 0 -2px var(--accent)}
  .display :global(.segments button:focus-visible){z-index:2}
  .switcher { padding:0; gap:0 }
  .switcher button { flex:1 0 0; min-width:max-content; background:var(--bar); border:0; border-top:2px solid transparent; border-radius:0; color:var(--dim);font-weight:600 }
  .switcher [aria-pressed=true] { color:var(--text); border-color:var(--accent); background:var(--panel) }
  .channels {display:inline-flex;flex:none;gap:var(--space-2);align-items:center}
  .channels[aria-expanded=true] {background:color-mix(in srgb,var(--accent) 16%,var(--panel));border-color:var(--focus)}
  button,select,input:not([type=checkbox]) { min-height:var(--control-sm); padding:var(--space-1) var(--space-2) }
  .switcher button,.recorder button { min-height:var(--control-md) }
  .layout { flex:1; display:grid; grid-template-columns:clamp(25em,34%,35em) minmax(0,1fr); min-width:0; min-height:0 }
  .layout.wide,.small .layout { grid-template-columns:minmax(0,1fr);position:relative }
  .small .dock{position:absolute;z-index:5;top:0;left:0;bottom:calc(var(--control-md) + var(--space-4));max-width:100%;width:31em;overflow:auto;box-shadow:3px 1px 6px #0004}
  .small .dock fieldset{flex:1 0 10em}
  .logger[hidden],.dock[hidden] { display:none }
  .dock { background:var(--panel); border-right:1px solid var(--line); gap:var(--space-2); padding-bottom:var(--space-2) }
  .dock .strip strong { margin-right:auto }
  fieldset { margin:0 var(--space-2); padding:0; border:0; min-width:0; min-height:0; flex:1; display:flex; flex-direction:column }
  fieldset:first-of-type { flex:1.65 }
  legend,.status,small,.path { color:var(--dim); font-size:.92em }
  legend { color:var(--text); font-weight:600; padding:var(--space-1) 0 }
  .scroll { flex:1; min-height:0; background:var(--bg); overflow:auto; scroll-padding:2.5em 0 0 }
  table { width:100%; font:inherit; font-size:.94em }
  td,th { text-align:center; padding:var(--space-1); min-width:0 }
  th { font-size:.96em }
  td { background:var(--bg) }
  tr:is(:hover,:focus-within) td { background:var(--bar) }
  .check { min-height:var(--control-sm); min-width:var(--control-sm); justify-content:center; border-radius:var(--radius) }
  .check:has(:enabled) { cursor:pointer }
  .check:has(:enabled):hover { background:var(--control) }
  .check:has(:focus-visible) { outline:2px solid var(--focus); outline-offset:-2px }
  td:has(.check) { padding:0 }
  .dock td:nth-child(2) { min-width:7em }
  .dock td select { max-width:8em; padding-inline:var(--space-1) }
  .readings td,.readings th { text-align:right; padding:var(--space-2) }
  .metric,.readings td,.elapsed strong span,.dock td small { font-family:var(--mono); font-variant-numeric:tabular-nums }
  .metric,.readings td,.dock td small,.destination { user-select:text }
  .quality { font:500 .92em var(--ui); color:var(--dim) }
  .readings td:first-child,.readings th:first-child,.dock td:nth-child(2) { text-align:left; font-family:inherit; overflow-wrap:anywhere }
  input { color:inherit; background:var(--bg); font:inherit; border:1px solid var(--line); border-radius:4px; min-width:0 }
  input[type=checkbox] { position:static; margin:0; width:var(--icon-md); height:var(--icon-md); accent-color:var(--accent) }
  input[type=checkbox]:enabled {cursor:pointer}
  input[type=text],input[type=number] { width:8em }
  .display { --view-pad:var(--space-3);padding:var(--space-2) }
  .pane > .strip { padding-inline:var(--view-pad) }
  .pane { overflow:auto; flex:1; min-height:0; min-width:0; background:var(--bg) }
  /* Reserve the visible space above the recorder for the active analysis.
     Keep expanded settings reachable via the pane's own scrollbar. */
  .pane:has(>.analysis:not([hidden])),.analysis:not([hidden]) { display:flex; flex-direction:column }
  .analysis:not([hidden]) { min-height:0; flex:1 }
  .empty { flex:1; min-height:100%; display:grid; justify-items:center; align-content:center; gap:var(--space-2); padding:var(--space-4); color:var(--dim); text-align:center }
  .dock .empty { min-height:0; overflow:auto; align-content:safe center }
  .empty strong { color:var(--text); font-size:1.1em }
  .idle i{width:32px;height:32px;margin-bottom:var(--space-1)}
  .idle b{color:var(--text);font-weight:600}
  /* Separate time axes can add vertical scrolling. Keep every plot at
     the same width while changing the scale on a single band. */
  .pane.graph { display:flex; flex-direction:column; scrollbar-gutter:stable }
  .status { gap:var(--space-3); overflow-wrap:anywhere }
  .status strong { color:var(--text) }
  .status .offline strong { color:var(--warn) }
  .path { padding:var(--space-1) var(--space-2); overflow-wrap:anywhere }
  .path select { max-width:min(65vw,36em) }
  .identity{display:inline-flex;align-items:center;min-width:4.8em;max-width:min(40vw,28em);padding:var(--space-1) var(--space-2);color:var(--warn);border:1px solid currentColor;border-radius:var(--radius);font-weight:600}
  .identity>span{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;direction:rtl}
  .identity.live{color:var(--good)}
  .source,.switcher,.presets{flex-wrap:nowrap;overflow:auto;white-space:nowrap;scrollbar-width:thin}
  .transport{flex:none;display:flex;align-items:center;justify-content:space-between;gap:var(--space-1);background:var(--bar);padding-right:var(--space-2)}
  .transport .source{min-width:0;flex:1}
  .transport>button:last-of-type {min-width:var(--control-sm)}
  .source-picker{anchor-name:--logger-source}
  .source-picker svg{flex:none}
  .source:has(:is(:popover-open,:global([open]))) .source-picker{border-color:var(--focus)}
  .play{min-width:4.6em}
  #sources:is(:popover-open,:global([open])){
    --menu-size:min(23em,calc(100vw - var(--space-4)));
    display:grid;position:fixed;position-anchor:--logger-source;margin:0;padding:var(--space-1);
    inset:3em auto auto var(--space-2);top:calc(anchor(bottom) + var(--space-1));
    left:min(anchor(left),calc(100vw - var(--menu-size) - var(--space-2)));
    width:var(--menu-size);max-height:calc(100dvh - 4em);overflow:auto;white-space:normal;
    border:1px solid var(--line);border-radius:var(--radius);color:var(--text);background:var(--panel)
  }
  #sources>button,#sources>small{justify-content:flex-start;text-align:left;padding:var(--space-2);border-color:transparent}
  #sources>button:not(:hover){background:transparent}
  #sources>button:enabled:hover{background:var(--hover)}
  #sources .choice{display:grid;gap:var(--space-1)}
  #sources label{padding:var(--space-2);justify-content:space-between}
  @container logger (width < 45em){
    .source,.transport{gap:var(--space-1)}
    .source .divider{margin:0}
    .source :is(select,button),.transport>button{padding-inline:var(--space-1)}
    .source .identity{max-width:16em}
  }
  @container logger (width < 39em){
    .source .divider{display:none}
    .transport{padding-right:var(--space-1)}
    .source {padding-inline:var(--space-1);gap:var(--space-1)}
  }
  .source label{flex-wrap:nowrap}
  .source .divider{width:var(--space-1);flex:none}
  .filter{display:flex;gap:var(--space-1);margin:0 var(--space-2)}
  .filter input{margin:0;flex:1}
  .dock .star{border:0;min-width:var(--control-sm);padding:0;background:transparent;float:right;font-size:1.15em;color:var(--dim)}
  .star[aria-pressed=true],.filter button:first-of-type{color:var(--warn)}
  .readings tr td:first-child{border-left:3px solid var(--meter)}
  .readings td:nth-child(2){font-weight:700;font-size:1.15em}
  .recorder,.elapsed{display:flex;align-items:center;gap:var(--space-2);min-width:0}
  .recorder{flex:none;container:recorder / inline-size;padding:var(--space-2) var(--view-pad);background:var(--panel);gap:var(--space-3)}
  .recorder button{flex:none;white-space:nowrap}
  .recording-error{color:var(--warn);min-width:0;overflow-wrap:anywhere;max-height:4.5em;overflow:auto}
  .elapsed{flex:1;flex-wrap:wrap;row-gap:0;line-height:1.2;color:var(--dim);overflow:auto;max-height:4.5em;white-space:nowrap;font-size:.96em}
  .elapsed strong{color:var(--text)}
  .elapsed .destination{flex:1;overflow:hidden;text-overflow:ellipsis;min-width:5em}
  .record{min-width:12.8em;font-weight:600}
  .record:enabled:not(.primary,.active,:hover){background:transparent}
  .record small{color:inherit}
  .record::before{content:"";width:.72em;height:.72em;border-radius:50%;background:currentColor}
  .record:enabled:not(.primary,.active)::before{background:var(--accent)}
  .record.active{border-color:var(--focus);background:color-mix(in srgb,var(--accent) 18%,var(--panel))}
  .record.active::before{border-radius:1px}
  .log-settings{margin-left:auto;anchor-name:--log-options}
  .log-settings i,.directory i,.reset i{width:var(--icon-md);height:var(--icon-md)}
  .recorder:has(+ :is(:popover-open,:global([open]))) .log-settings{border-color:var(--focus)}
  #recording-options:is(:popover-open,:global([open])){
    display:grid;grid-template-columns:auto minmax(0,1fr);align-items:center;gap:var(--space-2) var(--space-3);
    position:fixed;position-anchor:--log-options;margin:0;inset:auto var(--space-4) var(--space-4) auto;
    right:anchor(right);bottom:calc(anchor(top) + var(--space-1));
    width:min(28em,calc(100vw - 48px));max-height:max(8em,calc(100dvh - 11em));overflow:auto;
    padding:var(--space-3);background:var(--panel);color:var(--text);border:1px solid var(--line);border-radius:var(--radius)
  }
  .options-heading,.directory,.threshold{display:flex;align-items:center;justify-content:space-between;gap:var(--space-2);min-width:0}
  .options-heading{grid-column:1/-1}
  .options-heading button{width:var(--control-sm);padding:0;font-size:1.25em}
  .directory span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;direction:rtl;text-align:left}
  #recording-options :is(input:not([type=checkbox]),select){width:100%;min-width:0}
  .threshold{flex-wrap:wrap}
  .threshold select{flex:1 0 8.5em}
  .threshold input{flex:1 1 5em;font-family:var(--mono);font-variant-numeric:tabular-nums}
  .absolute{grid-column:2;min-height:var(--control-sm)}
  .absolute:has(:enabled){cursor:pointer}
  @container recorder (width < 42em){
    .log-settings{width:var(--control-md);padding:0}
    .log-settings span{display:none}
  }
  @container logger (width < 60em){
    .display{--view-pad:var(--space-2)}
    .strip.path{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:var(--space-1) var(--space-2)}
    .path label{flex-wrap:nowrap}
    .path select{min-width:0;max-width:none;flex:1}
    .path>span{grid-column:1/-1;overflow:hidden;text-overflow:ellipsis}
  }
  .presets{background:var(--panel)}
  .presets span{margin-left:auto;color:var(--dim)}
  .pane:has(.gauges){container-type:size;display:flex;flex-direction:column;min-height:0}
  .pane:has(.gauges) .presets{flex-shrink:0}
  .gauges.cluster{flex:1}
  .gauges{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,16.4em),1fr));grid-auto-flow:row dense;grid-auto-rows:minmax(7em,auto);gap:var(--space-2);padding:var(--space-2);background:var(--bg)}
  .gauge{min-width:0;min-height:14.65em;grid-row:span 2;display:flex;align-items:stretch;flex-direction:column;gap:var(--space-1);padding:var(--space-2);border:1px solid transparent;border-radius:var(--radius);background:var(--panel)}
  .gauge[data-size=Compact]{grid-row:span 1;min-height:9.65em}
  .gauge.open{grid-row:span 3;min-height:24em}
  .gauge.moving{opacity:.6}
  .gauge.drop{outline:2px dashed var(--focus);outline-offset:-2px}
  .gauge-head{display:flex;align-items:center;gap:var(--space-1);flex:none}
  .gauge-head span{color:var(--meter);font:.9em var(--mono);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:26%}
  .gauge-head button{padding:0;min-width:0;background:none;color:var(--text);border:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:block;font-weight:600;text-align:left;flex:1}
  .gauge-head button:not(.grip)::after{content:" ▾";color:var(--dim)}
  .gauge-head button[aria-expanded=true]::after{content:" ▴"}
  .gauge-head button:hover{color:var(--focus);text-decoration:underline}
  .gauge-head .grip{flex:none;color:var(--dim);cursor:grab;touch-action:none;font-size:1.13em;width:var(--control-sm);text-align:center}
  .settings{display:flex;flex-direction:column;gap:var(--space-2);margin:var(--space-1) auto 0;padding-top:var(--space-2);width:100%;max-width:22em}
  .settings label{justify-content:space-between;flex-wrap:nowrap}
  .settings-actions{display:flex;gap:var(--space-1);flex-wrap:wrap}
  .settings-actions button{flex:1;white-space:nowrap}
  .settings select{max-width:69%;min-width:0}
  .settings input[type=number]{width:5.2em;flex:1}
  .alarm,.alarm .gauge-head button:not(.grip){color:var(--focus);border-color:var(--focus);background:color-mix(in srgb,var(--accent) 10%,var(--panel))}
  .alarm :global(.instrument){--meter:var(--focus)}
  .alarm .gauge-head button:not(.grip){background:transparent}
  @container (min-width:35em){
    .gauge[data-size=Wide]{grid-column:span 2}
    .gauge[data-size=Featured]{grid-row:span 3;min-height:22em}
  }
  @container (min-width:52em){
    .gauge[data-size=Featured]{grid-column:span 2;grid-row:span 4;min-height:30em}
  }
  @container (min-width:52em){
    .cluster{grid-template-columns:1.6fr 1fr 1fr}
    .cluster>.gauge:first-child{grid-column:span 1;grid-row:span 5}
    .cluster>.gauge:last-child:not(.open)[data-size=Standard]{grid-column:span 2;grid-row:span 1;min-height:9.5em}
  }
  @container (height < 17em){
    .gauge:not(.open){min-height:8.4em;grid-row:span 1}
    .gauges{grid-auto-rows:auto}
    .presets{padding-block:0}
  }
  @container logger (width < 72em) or (height < 36em){
    .display{padding:var(--space-1)}
    .source,.status,.path{padding:var(--space-1);gap:var(--space-1)}
    .status,.path{flex-wrap:nowrap;overflow:auto;white-space:nowrap;scrollbar-width:thin}
    .display .recorder{padding-block:var(--space-1);gap:var(--space-2)}
  }
</style>
