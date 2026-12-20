<script lang="ts">
  import {popoverTag} from "./popovers";
  import { onMount } from "svelte";
  import { palettes, type Palette, type Position, type View } from "./document";
  import {axisLabels,label} from "./workspace";
  import {scaleLabels} from "./numeric";
  import Curve from "./Curve.svelte";
  import ChartTools from "./ChartTools.svelte";
  import {home,directions,cameraName,slice,series,dragValue,type CameraView,type ReferenceLayer,type ChartSource,type EditPoint} from "./chart";
  import TableHeader from "./TableHeader.svelte";
  import { surfaceModel, type SurfaceModel } from "./surface";
  import type { createRenderer } from "./surface-renderer";

  let {view,position,onselect,paletteName="Classic Rainbow",source,onedit,cameras=false,linked=$bindable(false),nav=$bindable(home),sliceView,studioPlot}:{
    studioPlot?:string;
    sliceView?:(section:string)=>View;
    source?:ChartSource;onedit?:EditPoint;cameras?:boolean;linked?:boolean;nav?:CameraView;
    view: View; position: Position; onselect: (p: Position) => void; paletteName?: Palette;
  } = $props();
  // Untouched arrays retain their identity when another table in this ROM changes.
  const { active, x, y, cells } = $derived(view);
  const valid = $derived(x.length > 1 && y.length > 1);

  const viewpoint=$derived(cameraName(nav));
  let shading=$state("Smooth"),wire=$state(true);
  let localPlot=$state("Surface"),options=$state(false);
  const section=$derived(studioPlot??localPlot);
  let width=$state(0),height=$state(0);
  const compact=$derived(width<360 && height<168);
  const optionsId=$props.id();
  let toolsWidth=$state(360),barWidth=$state(0);
  const tucked=$derived(!studioPlot && barWidth<toolsWidth);
  let optionsButton=$state<HTMLButtonElement>();

  let optionsPanel:HTMLElement|undefined;
  function positionOptions(event:ToggleEvent & {currentTarget:HTMLElement}){
    options=event.newState==="open";
    optionsPanel=options?event.currentTarget:undefined;
    fitOptions();
  }
  function fitOptions(){
    if(!optionsPanel || !optionsButton)return;
    // Keep the trigger reachable even if neither side fits the entire panel.
    const {top,bottom}=optionsButton.getBoundingClientRect();
    optionsPanel.style.maxHeight=Math.max(0,Math.floor(Math.max(top,innerHeight-bottom)-12))+"px";
  }
  let layer=$state<ReferenceLayer>("Values"),editing=$state(false);
  let change=$state<{point:Position;start:number;value:number}>();
  const data=$derived(series(cells,layer,layer.startsWith("Source")?source:undefined));
  const camera=$derived(nav);
  const column=$derived(section==="Column");
  const folded=$derived(view.folded_volts);
  const xLabels=$derived(axisLabels(x,false)),yLabels=$derived(axisLabels(y,false));
  const caption=(name:string,axis:string)=>name.replace(/ \(raw value\)$/i,"").trim() || axis;
  const xName=$derived(folded && /volts?|\(v\)/i.test(view.x_label)?"Column offset (V)":caption(view.x_label,"X"));
  const yName=$derived(folded && /volts?|\(v\)/i.test(view.y_label)?"Row start (V)":caption(view.y_label,"Y"));
  const units=$derived(view.unit.replace(/\s*\[limit\s*=.*?\]/i,""));
  const sliced=$derived.by(()=>{
    if(sliceView)return sliceView(section);
    const p={row:position.row??0,col:position.col??0};
    const cells=[slice(view.cells,p,column)];
    const axis=column?view.y:view.x;
    if(folded){
      const x=axis.map((v,i)=>{
        const real=folded[column?i*view.x.length+p.col:p.row*view.x.length+i];
        return {...v,real,raw:null,text:String(real)};
      });
      return {...view,cells,x,x_label:"Voltage (V)",x_unit:"V"};
    }
    return {...view,cells,x:axis,x_label:column?view.y_label:view.x_label,
      x_unit:column?view.y_unit:view.x_unit};
  });
  const slicePoint=(p:Position)=>column?{row:p.col,col:position.col??0}:{row:position.row??0,col:p.col};
  let overlay=$state.raw<SurfaceModel>();
  let flipX = $state(false);
  let flipY = $state(false);
  let stepped = $state(false);
  let problem = $state("");
  let canvas: HTMLCanvasElement;
  let axes: HTMLCanvasElement;
  let dot: HTMLSpanElement;
  let xPin: HTMLSpanElement, yPin: HTMLSpanElement;
  let plot: HTMLDivElement;
  let renderer: ReturnType<typeof createRenderer> | undefined;
  let frame = 0;

  let model = $state.raw<SurfaceModel>();
  let lastTable = -1;
  let limits: SurfaceModel["limits"] | undefined;
  let row = $derived(position.row);
  let col = $derived(position.col);
  let selected = $derived(row!==null && col!==null?data.cells[row]?.[col]:null);
  const voltage=$derived(row!==null && col!==null?folded?.[row*x.length+col]:undefined);
  let previousLayer="";
  let refit=$state(0);

  $effect(() => {
    if (!valid) { model = undefined; return; }
    if (lastTable !== active) {
      if(lastTable!==-1)nav=home;
      lastTable=active;
      flipX = flipY = stepped = false;
      limits = undefined;
    }
    void refit;
    if(previousLayer!==layer){limits=undefined;previousLayer=layer;}
    const style={flipX,flipY,stepped};
    let shared;
    if(data.reference||data.delta){
      let min=Infinity,max=-Infinity;
      for(const row of data.reference??data.cells)for(const v of row){min=Math.min(min,v.real);max=Math.max(max,v.real);}
      if(data.delta){max=Math.max(Math.abs(min),Math.abs(max));min=-max;}
      shared={min,max};
    }
    const next=surfaceModel({x,y,cells:data.cells},style,limits,shared);
    limits=next.limits;
    overlay=data.reference?surfaceModel({x,y,cells:data.reference},style,limits):undefined;
    model = next;
  });

  let redraw = false;
  function schedule(full=true){
    redraw ||= full;
    if(!frame&&renderer)frame=requestAnimationFrame(paint);
  }
  function paint(){
      frame = 0;
      if (problem || !model || !renderer || !plot.clientWidth || !plot.clientHeight) return;
      try {
        if (redraw) {
          renderer.draw(model,nav,paletteName,[xName,yName,units||"Value"],
            {shading,wire,delta:!!data.delta,reference:overlay});
          redraw = false;
        }
        renderer.mark(selected ? position : null);
        plot.dataset.rendered = "true";
      } catch {
        problem = "Could not draw this surface. You can still use the grid.";
      }
  }

  // The marker is a DOM overlay. Moving it does not redraw the WebGL scene or axes.
  $effect(() => {
    if (model && camera) {
      void paletteName;void shading;void wire;void overlay;
      schedule();
    }
  });
  $effect(() => {
    void position.row;
    void position.col;
    schedule(false);
  });

  onMount(() => {
    let alive = true;
    const repaint = () => schedule();
    // ResizeObserver runs immediately before paint. Draw the new size in this
    // frame rather than leaving a stretched surface for another refresh.
    const resize=new ResizeObserver(()=>{
      if(frame)cancelAnimationFrame(frame);
      redraw=true;
      paint();
    });
    resize.observe(plot);
    const theme = new MutationObserver(repaint);
    theme.observe(document.documentElement, { attributes: true });
    const app = plot.closest(".app");
    if (app) theme.observe(app, { attributes:true, attributeFilter:["class"] });
    function unavailable(event?:Event) {
      event?.preventDefault();
      problem = "3D rendering is unavailable. You can still use the grid.";
      delete plot.dataset.rendered;
    }
    function restore(){
      problem="";
      schedule();
    }
    canvas.addEventListener("webglcontextlost", unavailable);
    canvas.addEventListener("webglcontextrestored",restore);
    window.addEventListener("resize", repaint);
    import("./surface-renderer").then(({ createRenderer }) => {
      if (!alive) return;
      renderer = createRenderer(canvas, axes, dot, xPin, yPin);
      schedule();
    }).catch(() => { if (alive) unavailable(); });
    return () => {
      alive = false;
      cancelAnimationFrame(frame);
      resize.disconnect();
      theme.disconnect();
      window.removeEventListener("resize", repaint);
      canvas.removeEventListener("webglcontextlost", unavailable);
      canvas.removeEventListener("webglcontextrestored",restore);
      renderer?.dispose();
    };
  });

  function reset() {
    if (!valid) return;
    nav = {...home,orthographic:nav.orthographic};
    limits=undefined;
    refit++;
  }

  function standard(name:string){
    const direction=directions.find(p=>p.name===name);
    if(direction)nav={...home,orthographic:nav.orthographic,azimuth:direction.azimuth,elevation:direction.elevation};
  }
  function zoom(steps: number) {
    nav = { ...nav, zoom: Math.max(0.25, Math.min(5, nav.zoom * 1.08 ** steps)) };
    move(0, 0, true);
  }

  function scroll(event: WheelEvent) {
    event.preventDefault();
    const steps = event.deltaMode ? event.deltaY / 3 : event.deltaY / 100;
    zoom(-steps);
  }

  function move(dx: number, dy: number, pan: boolean) {
    const w = Math.max(1, canvas.clientWidth);
    const h = Math.max(1, canvas.clientHeight);
    if (pan) {
      const clamp = (offset: number, size: number) => {
        const limit = 0.36 + 0.38 * nav.zoom * Math.min(w, h) / size;
        return Math.max(-limit, Math.min(limit, offset));
      };
      nav = { ...nav, dx: clamp(nav.dx + dx / w, w), dy: clamp(nav.dy + dy / h, h) };
    } else {
      nav = { ...nav, azimuth: nav.azimuth - dx / w * 180, elevation: nav.elevation + dy / h * 180 };
    }
  }

  function key(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if(event.key==="Escape"&&drag){drag=null;change=undefined;event.preventDefault();event.stopPropagation();return;}
    switch (event.key) {
      case "Home": reset(); break;
      case "-": zoom(-1); break;
      case "+":
      case "=": zoom(1); break;
      case "ArrowDown": move(0, 12, event.shiftKey); break;
      case "ArrowUp": move(0, -12, event.shiftKey); break;
      case "ArrowLeft": move(-12, 0, event.shiftKey); break;
      case "ArrowRight": move(12, 0, event.shiftKey); break;
      default: return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  let drag: { x: number; y: number; id: number; pan: boolean; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.button > 1 || !renderer || drag) return;
    e.preventDefault();
    plot.focus({ preventScroll: true });
    plot.setPointerCapture(e.pointerId);
    if(editing && onedit && e.button===0){
      const point=renderer.pick(e.clientX,e.clientY);
      if(!point||!cells[point.row][point.col].editable)return;
      change={point,start:e.clientY,value:cells[point.row][point.col].real};
    }
    drag = { x: e.clientX, y: e.clientY, id: e.pointerId, pan: e.button === 1, moved: false };
  }
  function motion(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 3) return;
    if(change&&model)change.value=dragValue(view,change.point,e.clientY-change.start,model.high-model.low,plot.clientHeight*nav.zoom);
    else move(dx,dy,drag.pan);
    drag.moved = true;
    drag.x = e.clientX;
    drag.y = e.clientY;
  }
  function up(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    motion(e);
    if(change){
      if(drag.moved && change.value!==cells[change.point.row!][change.point.col!].real)onedit?.(change.point,change.value);
      else onselect(change.point);
      change=undefined;
    }else if (!drag.moved && !drag.pan) {
      const cell = renderer?.pick(e.clientX, e.clientY);
      if (cell) onselect(cell);
    }
    drag = null;
  }
</script>

<svelte:window onresize={()=>{if(optionsPanel)requestAnimationFrame(fitOptions);}}/>

{#snippet cameraTools()}
  <label class="chart-picker" title="Camera view">
    <i aria-hidden="true" style="--icon:url(/icons/camera.svg)"></i>
    <select aria-label="Camera view" value={viewpoint} onchange={e=>standard(e.currentTarget.value)}>
      {#each directions as p}<option>{p.name}</option>{/each}<option disabled>Custom</option>
    </select>
  </label>
  {#if onedit||source}<ChartTools bind:layer bind:editing {source} editable={!!onedit}/>{/if}
{/snippet}

<div class="surface" class:compact bind:clientWidth={width} bind:clientHeight={height} data-testid="surface"
  style:--options-anchor={"--view-"+optionsId}>
  <span class="font-probe" bind:clientWidth={toolsWidth}></span>
  {#if !studioPlot}
    <div class="metadata" style:padding-inline="var(--space-2)">
      <TableHeader {view}/>
    </div>
  {/if}
  {#if !studioPlot || section==="Surface"}
  <div class="controls" class:surface-tools={section==="Surface"} role="group" aria-label="Chart controls" bind:clientWidth={barWidth}>
    {#if !studioPlot}
      <select aria-label="Slice" bind:value={localPlot}><option>Surface</option><option>Row</option><option>Column</option></select>
    {/if}
    {#if section==="Surface"}
      <div class="tools">
        <button class="reset" onclick={reset} aria-label="Reset view" title="Reset view · Camera, pan and zoom (Home)">
          <i aria-hidden="true" style="--icon:url(/icons/reset-view.svg)"></i>
        </button>
        {#if !tucked}
          {@render cameraTools()}
        {:else if editing}
          <span class="editing-mode" title="Point editing active"><i aria-hidden="true" style="--icon:url(/icons/edit-points.svg)"></i><span>Editing</span></span>
        {/if}
        <span class="hint">{editing?"Drag a point to edit · Esc to cancel":"Left drag to orbit · Middle drag to pan · Wheel to zoom"}</span>
        <button class="options-toggle" bind:this={optionsButton} aria-label="View options" aria-expanded={options} popovertarget={optionsId}
          title={tucked?"View options · Camera, layers and display":"View options · Projection, shading, grid and axes"}>
          <i aria-hidden="true" style="--icon:url(/icons/adjust.svg)"></i>
          <svg aria-hidden="true" viewBox="0 0 12 12"><path d="m2 4 4 4 4-4"/></svg>
        </button>
      </div>
    {/if}
  </div>
  {/if}
  {#if section==="Surface"}
    <svelte:element this={popoverTag} class="options" id={optionsId} popover="auto" role="group" aria-label="Surface view options"
      onbeforetoggle={positionOptions}>
      <strong>View options</strong>
      {#if tucked}{@render cameraTools()}{/if}
      <label class="field">Projection
        <select aria-label="Projection" value={nav.orthographic?"Orthographic":"Perspective"} onchange={e=>nav={...nav,orthographic:e.currentTarget.value==="Orthographic"}}>
          <option>Perspective</option><option>Orthographic</option>
        </select>
      </label>
      <label class="field">Surface style
        <select aria-label="Surface style" bind:value={shading}><option>Smooth</option><option>Flat</option><option>Wireframe</option></select>
      </label>
      <button aria-pressed={wire} onclick={()=>wire=!wire} disabled={shading==="Wireframe"} title={shading==="Wireframe"?"Wireframe always shows grid lines":"Show surface grid lines"}>
        <i aria-hidden="true" style="--icon:url(/icons/grid-lines.svg)"></i>Grid lines
      </button>
      <button aria-pressed={stepped} onclick={() => stepped = !stepped}
        title="Display flat tiles at the stored values"><i aria-hidden="true" style="--icon:url(/icons/stepped.svg)"></i>Stepped</button>
      <button aria-pressed={flipX} onclick={() => flipX = !flipX}><i aria-hidden="true" style="--icon:url(/icons/flip-x.svg)"></i>Flip X</button>
      <button aria-pressed={flipY} onclick={() => flipY = !flipY}><i aria-hidden="true" style="--icon:url(/icons/flip-y.svg)"></i>Flip Y</button>
      {#if cameras}
        <button class="link" aria-pressed={linked} onclick={()=>{linked=!linked;if(linked)nav={...nav};}}>
          <i aria-hidden="true" style="--icon:url(/icons/link-cameras.svg)"></i>Link cameras
        </button>
      {/if}
      <button class="dismiss" aria-label="Close view options" title="Close view options (Esc)" popovertarget={optionsId} popovertargetaction="hide">
        <i aria-hidden="true" style="--icon:url(/icons/close.svg)"></i>
      </button>
    </svelte:element>
  {/if}

  {#if section!=="Surface"}
    <Curve view={sliced} bind:layer position={{row:0,col:column?position.row:position.col}} onselect={p=>onselect(slicePoint(p))}
      source={source?{name:source.name,cells:[slice(source.cells,position,column)]}:undefined}
      onedit={onedit?(p,v)=>onedit?.(slicePoint(p),v):undefined}/>
  {/if}
  <div class="viewport" class:off={section!=="Surface"}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (The 3D viewport is a custom keyboard-navigable application.) -->
    <div class="plot" class:editing role="application" tabindex="0" bind:this={plot} data-testid="plot"
      aria-label={view.table + " surface. Arrows to orbit, Shift and arrows to pan, plus and minus to zoom, Home to reset."}
      data-camera={JSON.stringify(nav)}
      onwheel={scroll} onkeydown={key} onpointerdown={down} onpointermove={motion}
      onpointerup={up} onlostpointercapture={()=>{drag=null;change=undefined;}}>
      {#if change}<strong class="editing-value">{change.value} {view.unit} · Esc to cancel</strong>{/if}
      <canvas aria-hidden="true" bind:this={axes}></canvas>
      <canvas aria-hidden="true" bind:this={canvas}></canvas>
      <span aria-hidden="true" class="dot" hidden bind:this={dot} data-testid="marker"></span>
      <span aria-hidden="true" class="coordinate" hidden bind:this={xPin}></span>
      <span aria-hidden="true" class="coordinate" hidden bind:this={yPin}></span>
      {#if problem || !valid}<div class="problem" role="alert">{problem || "A surface needs at least two rows and columns."}</div>{/if}
    </div>
    {#if model && !problem}
      {@const range=scaleLabels([model.high,(model.low+model.high)/2,model.low])}
      <div class="scale" aria-label="Surface range" title={view.unit} data-unit={units}>
        <div style:background={"linear-gradient(to top," + (data.delta?["#4b95fc","#8993a1","#ff5e6d"]:palettes[paletteName]).join(",") + ")"}></div>
        <span>{range[0]}</span>
        <span>{model.low===model.high?"":range[1]}</span>
        <span>{model.low===model.high?"":range[2]}</span>
      </div>
    {/if}
  </div>

  {#if section==="Surface"}
  <div class="readout copyable" data-testid="surface-selection">
    {#if selected}
      <span title={view.x_label}>{compact?"X":xName} <strong>{col === null ? "—" : xLabels[col]}</strong></span>
      <span title={view.y_label}>{compact?"Y":yName} <strong>{row === null ? "—" : yLabels[row]}</strong></span>
      {#if voltage!==undefined}<span title={voltage+" V"}>Voltage <strong>{Number(voltage.toPrecision(9))} V</strong></span>{/if}
      <span title={view.unit}>{#if data.delta}Δ{:else}<span class="value-label">Value</span>{/if} <strong>{data.delta?selected.text:label(selected,false,view.step)} {units}</strong></span>
    {:else}
      Select a cell in the table to inspect the surface
    {/if}
  </div>
  {/if}
</div>

<style>
  .surface {
    min-width: 0;
    flex:1;
    min-height:0;
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    grid-template-rows: auto auto minmax(0, 1fr) auto;
    background: var(--bg);
    container-type: size;
    position:relative;
  }
  .font-probe {width:max(360px,30em)}
  .metadata {grid-area:1/1/2/-1;background:var(--panel);min-height:0;min-width:0}
  .metadata :global(.heading) {row-gap:var(--space-1)}
  .metadata :global(.tags) {flex-wrap:nowrap;max-width:100%}
  .metadata :global(.tags span:not(:first-child)) {flex:none}
  .controls, .readout {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    min-width: 0;
    gap: var(--space-1) var(--space-2);
    padding: var(--space-1) var(--space-3);
    color: var(--dim);
    font-size: 1em;
  }
  .viewport.off{display:none}
  .controls{grid-area:2/1/3/-1;flex-wrap:nowrap;white-space:nowrap;padding-inline:var(--space-2);gap:var(--space-3)}
  .tools {flex:1;min-width:0;display:flex;align-items:center;gap:var(--space-1)}
  .tools :global(.chart-picker + .chart-picker){margin-left:var(--space-2)}
  .controls button,.controls>select,.field select,.options button {
    min-height:var(--control-sm);min-width:0;padding-block:0;
  }
  .controls button,.controls>select {flex:none;color:var(--text)}
  .controls .reset,.options .dismiss {padding:0;width:var(--control-sm)}
  .controls .options-toggle {gap:var(--space-1);margin-left:auto;anchor-name:var(--options-anchor)}
  .options-toggle svg {width:12px;height:12px;stroke:currentColor;fill:none;stroke-width:1.75}
  .options-toggle[aria-expanded=true]{border-color:var(--focus);background:var(--bar)}
  .options-toggle[aria-expanded=true] svg {transform:rotate(180deg)}
  .editing-mode {display:flex;gap:var(--space-1);align-items:center;color:var(--focus)}
  .hint {margin-left:auto}
  .options {
    --panel-width:min(max(288px,22em),100vw - 16px);
    position:fixed;width:var(--panel-width);max-height:calc(100vh - 16px);overflow:auto;
    color:var(--text);background:var(--panel);padding:var(--space-3);border:1px solid var(--line);
    border-radius:8px;box-shadow:0 4px 12px #0003;
    grid-template-columns:repeat(2,minmax(0,1fr));gap:var(--space-2);
  }
  .options:is(:popover-open,:global([open])) {display:grid}
  @supports (top:anchor(bottom)) {
    .options {
      margin:0;inset:auto;position-anchor:var(--options-anchor);
      right:clamp(8px,anchor(right),100vw - var(--panel-width) - 8px);
      top:calc(anchor(bottom) + 4px);position-try-fallbacks:flip-block;
    }
  }
  .options strong,.link,.options :global(.point-edit),.options :global(.chart-picker:first-of-type:has(+ .field)){grid-column:1/-1}
  .options strong {line-height:var(--control-sm);font-weight:600}
  .options :global(.chart-picker){max-width:none}
  .options .dismiss {position:absolute;right:8px;top:12px;background:transparent;border-color:transparent;color:var(--dim)}
  .dismiss:hover:enabled {background:var(--control);color:var(--text)}
  .field {display:grid;gap:var(--space-1);color:var(--dim);min-width:0}
  .field select {color:var(--text);width:100%}
  .options button[aria-pressed=true] {box-shadow:inset 0 -2px var(--accent)}
  .plot.editing{cursor:ns-resize}
  .editing-value {
    position:absolute; z-index:1; top:var(--space-1); left:var(--space-1);
    background:var(--panel); padding:var(--space-1) var(--space-2);
    color:var(--warn); font-family:var(--mono); font-variant-numeric:tabular-nums; pointer-events:none;
  }
  .viewport, .surface > :global(figure) {grid-area:3/1/4/-1;min-width:0;min-height:0}
  .viewport {display:flex}
  .plot {position:relative;flex:1;min-width:0;min-height:0;cursor:grab;touch-action:none;overflow:hidden}
  .plot:active { cursor: grabbing; }
  .plot:focus-visible { outline-offset: -2px; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .dot,.coordinate {
    position: absolute;
    left: 0;
    top: 0;
    width: 10px;
    height: 10px;
    background: var(--accent);
    border: 1.5px solid var(--text);
    box-shadow:0 0 0 1.5px var(--bg);
    border-radius: 50%;
    pointer-events: none;
  }
  .scale {
    align-self: center;
    display: grid;
    height: 76%;
    grid-template-columns: 6px auto;
    justify-items: start;
    align-items: center;
    column-gap:var(--space-2);
    padding-right:var(--space-2);
    color: var(--dim);
    font: .92em var(--mono);
    font-variant-numeric:tabular-nums;
  }
  .scale div { grid-row: 1 / 4; align-self: stretch; width: 100%; }
  .scale span:first-of-type { align-self: start; }
  .scale span:last-child { align-self: end; }
  .problem {position:absolute;inset:0;background:var(--bg);display:grid;place-items:safe center;padding:var(--space-2);overflow:auto}
  .coordinate {width:7px;height:7px;border-radius:2px;background:var(--focus);border-color:var(--bg);box-shadow:none}
  .readout {
    grid-area:4/1/5/-1;
    column-gap:var(--space-4);
    font-size:1em;
    overflow-wrap:anywhere;
    max-height:28cqh;
    overflow:auto;
    scrollbar-width:thin;
  }
  .readout strong {font:.92em var(--mono);font-weight:700;font-variant-numeric:tabular-nums;color:var(--text)}
  @container (width < 80em) { .hint {display:none} }
  @container (width < 46em) {
    .controls {gap:var(--space-2)}
    .tools :global(.point-edit) {padding:0;width:var(--control-sm)}
    .tools :global(.point-edit span) {display:none}
    .controls>select,.controls .options-toggle {padding-inline:var(--space-1)}
    .tools :global(.chart-picker + .chart-picker) {margin-left:var(--space-1)}
  }
  @container (width < 34em) {
    .tools :global(.chart-picker i) {display:none}
    .tools :global(.chart-picker select) {padding-left:var(--space-1)}
  }
  /* The frame / Studio caption already identifies the map. */
  @container (height < 42em) or (width < 50em) { .metadata {display:none} }
  @container (max-width: 31em) or (height < 16em) {
    .controls,.readout {padding-inline:var(--space-1)}
    .readout {column-gap:var(--space-2)}
  }
  @container (width < 28em) and (height >= 18em) {
    .scale {position:relative}
    .scale::before {content:attr(data-unit);position:absolute;bottom:calc(100% + var(--space-1));right:var(--space-2);white-space:nowrap;pointer-events:none}
  }
  /* A value can change sign while editing. Reserve two lines on narrow tiles
     so wrapping its units never moves the camera viewport. */
  @container (width < 32em) and (height >= 14em) {
    .readout {height:calc(2lh + var(--space-3));align-content:safe center}
  }
  @container (height < 14em) {
    .readout{flex-wrap:nowrap;white-space:nowrap}
  }
  /* Reserve a single row beside the tools for the reading. Nothing floats
     over the plot, even in the shortest Freeform window. */
  @container (height < 12em) {
    .controls {padding-block:0}
    .surface-tools {grid-column:1}
    .readout {grid-area:2/2/3/3;max-height:calc(var(--control-sm) + var(--space-3));padding-block:0;flex-wrap:wrap;white-space:normal;align-content:start}
    .readout > span:last-child {order:-1}
    .value-label {display:none}
    .scale span:nth-child(3) { display:none }
    .scale span:last-child { grid-row:3 }
  }
  @container (height < 10em) { .scale {display:none} }
  .compact .surface-tools {grid-column:1/-1;padding-block:0}
  @container (width < 22em) or ((height < 12em) and (width < 36em)) {
    .editing-mode span {display:none}
  }
  .compact .readout {grid-area:4/1/5/-1;flex-wrap:nowrap;white-space:nowrap;padding-block:0;line-height:1.1}
  .compact .value-label {display:none}
  .compact .readout > span:last-child {order:-1}
</style>
