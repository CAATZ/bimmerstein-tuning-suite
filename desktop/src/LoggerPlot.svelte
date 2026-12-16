<script lang="ts">
  import {graphTheme} from "./theme";
  import { adjustAxis, exportPlot, graphModel, graphCsv, reading, channelColor, type AxisOptions, type AxisRange, type Gauge,type GraphMode,type Overview,
    type PlotLabel, type PlotOptions, type PlotRanges, type Sample, type Series } from "./logger";
  import { coarseTicks } from "./surface";
  import { elideMiddle } from "./workspace";

  let plot: SVGSVGElement;
  let { rows, samples, mode, origin, point, other, ranges = $bindable(), options = $bindable(), menu, inspect,comparison,theme,thresholds }: {
    other?:number;inspect:(a:number,b?:number)=>void;comparison?:Overview;theme:ReturnType<typeof graphTheme>;
    mode:GraphMode;thresholds:Map<string,Gauge["threshold"]>;
    ranges: PlotRanges; options: PlotOptions; menu: (e: MouseEvent) => void;
    rows: Series[]; samples: Sample[];
    origin: number; point: number;
  } = $props();

  const combined=$derived(mode==="Combined"||mode==="Normalized");
  const color=(row:Series)=>channelColor(row.id,theme.light);
  let clientWidth = $state(0);
  let clientHeight = $state(0);
  let em = $state(12);
  // Keep text at the selected size even when the graph needs to scroll.
  const width = $derived(Math.max(264, clientWidth*12/(em || 12)));
  const graph = $derived(graphModel(rows, samples, combined, origin, width, clientHeight*12/(em || 12), ranges, options,mode,comparison));
  const reference=$derived(mode==="Compare"?comparison:undefined);
  const plotted=$derived(samples.length>0 || !!reference?.samples.length);
  const columnWidth = $derived(Math.min(width/graph.columns,300));
  const keyX=(i:number)=>(i%graph.columns)*columnWidth+10;
  const keyY=(header:number,i:number)=>header+12+Math.floor(i/graph.columns)*20;
  // Keep the same native line primitives in the chart, key and static SVG.
  // Dashes are reserved for a reference recording and warning thresholds.
  const symbols=[
    [[-3,-3,3,3],[-3,3,3,-3]],
    [[0,-4,4,3],[4,3,-4,3],[-4,3,0,-4]],
    [[-3,-3,3,-3],[3,-3,3,3],[3,3,-3,3],[-3,3,-3,-3]],
    [[-4,0,4,0],[0,-4,0,4]],
    [[0,-4,4,0],[4,0,0,4],[0,4,-4,0],[-4,0,0,-4]],
    [[-4,-3,4,-3],[4,-3,0,4],[0,4,-4,-3]],
    [[-2,-4,-2,4],[2,-4,2,4]],
    [[-4,-2,4,-2],[-4,2,4,2]]
  ];
  // Keep labels out of WebView2's repeated SVG layout. The screen and the
  // exported SVG share the same text, baselines and anchors.
  const {ticks, grid} = $derived.by(() => {
    const labels: PlotLabel[] = [];
    const grid: {x1:number;y1:number;x2:number;y2:number}[] = [];
    if (!plotted) return {ticks:labels, grid};
    for (const [i,band] of graph.bands.entries()) {
      for (const {value,label} of band.ticks) {
        const y = band.y(value);
        labels.push({ value:label, x:graph.left-5, y:y+4, anchor:"end" });
        if (options[i]?.y.grid) grid.push({x1:graph.left,x2:graph.right,y1:y,y2:y});
      }
    }
    const limit = Math.max(2, Math.floor((graph.right-graph.left)/40));
    // A tight zoom can expose many fractional digits. Keep the labels separate
    // without measuring text or triggering layout on every new sample.
    const times = coarseTicks(graph.time.low, graph.time.high, limit, graph.byIndex);
    for (const [i,band] of graph.bands.entries()) {
      const inverted=options[i]?.x.inverted;
      const show=graph.separateTime || i===graph.bands.length-1;
      if (!show && !options[i]?.x.grid) continue;
      let edge=0;
      for (const value of inverted ? [...times].reverse() : times) {
        const p=graph.position(value),x=inverted?graph.left+graph.right-p:p;
        if(options[i]?.x.grid)grid.push({x1:x,x2:x,y1:band.top,y2:band.base});
        const half=String(value).length*3.5;
        if (!show || x-half<edge || x+half>width) continue;
        labels.push({value,x,y:band.base+14,anchor:"middle"});
        edge=x+half+4;
      }
    }
    return {ticks:labels,grid};
  });

  const legend = $derived.by(() => {
    const labels: PlotLabel[] = [];
    for (const [index,band] of graph.bands.entries()) {
      band.traces.forEach(({row},i) => {
        const y=keyY(band.header,i)+4;
        const transform = band.transform;
        const direction=options[index]?.x.inverted?(graph.byIndex?"← samples · ":"← time · "):"";
        const name = direction+(mode==="Normalized"?"% · ":"")+(transform==="log10" ? "log₁₀ " : transform==="derivative" ? "d/dt " : "")+row.name+" ["+row.id+"]";
        const refOnly=!samples.length && reference?.units.some(([id,u])=>row.id===id&&u===row.units);
        const sample=refOnly?reference?.samples.at(-1):samples[point];
        const label = (refOnly?"Ref · ":"")+row.format(reading(sample,row.id),refOnly)+" "+row.units;
        const start=keyX(i)+26,end=keyX(i)+columnWidth-22;
        const room=end-start-Math.max(92,7.25*label.length+12);
        const title=elideMiddle(name,Math.max(12,room),1);
        labels.push({value:title,x:start,y,anchor:"start",color:theme.text});
        labels.push({ value:label, x:end, y, anchor:"end", color:color(row), mono:true });
      });
    }
    return labels;
  });
  const labels = $derived([...ticks,...legend]);
  export function svg() {
    return exportPlot(plot, labels);
  }
  export function csv() { return graphCsv(rows,samples); }
  export async function png() {
    const image = new Image();
    image.src = "data:image/svg+xml;charset=utf-8,"+encodeURIComponent(svg());
    await image.decode();
    // The async WebView2 canvas encoder can wait seconds for idle time in a
    // background window. Encode only on explicit export, at the SVG export size.
    const canvas=Object.assign(document.createElement("canvas"),{width:image.naturalWidth,height:image.naturalHeight});
    // Use the CPU readback path for this disposable export canvas. GPU
    // antialiasing can change individual pixels between Copy and Save.
    canvas.getContext("2d",{willReadFrequently:true})!.drawImage(image,0,0);
    const png=atob(canvas.toDataURL("image/png").split(",")[1]);
    if(!png.length)throw Error("Image export failed. Reduce the plot height and try again.");
    const bytes=new Uint8Array(png.length);
    for(let i=0;i<png.length;i++)bytes[i]=png.charCodeAt(i);
    return bytes;
  }

  type Target = { index: number; x?: number; y?: number };
  let active = $state(0);
  let drag: { target: Target; id: number; measure:boolean;moved:boolean;zoom: boolean; box: boolean; x: number; y: number; scale: number } | undefined;
  let rectangle = $state.raw<{x:number;y:number;width:number;height:number}>();
  let suppressMenu = false;

  function axisDraft(axis: AxisRange, auto: boolean, style?: AxisOptions) {
    // Match Qt's five significant digits without rounding an unchanged range.
    const min = Number(axis.low.toPrecision(5)), max = Number(axis.high.toPrecision(5));
    const low = min < max ? min : axis.low, high = min < max ? max : axis.high;
    return {low,high,initial:{low,high},exact:{low:axis.low,high:axis.high},
      auto, grid:false, inverted:false, mouse:true, visible:false, pan:!!style?.span, ...style};
  }
  let dialog: HTMLDialogElement;
  let linkValues = $state(false);
  let opacity = $state(100);
  let transform = $state<NonNullable<PlotOptions[number]["transform"]>>("raw");
  let reduction = $state<NonNullable<PlotOptions[number]["reduction"]>>("peak");
  let bucket = $state(1);
  let draft = $state({x:axisDraft({low:0,high:1},true),y:axisDraft({low:0,high:1},true),points:false,box:false});
  const axes = ["x","y"] as const;
  const valueUnits = $derived.by(()=>{
    if(mode==="Normalized")return "Normalized (%)";
    const units=new Set(graph.bands[active]?.traces.map(({row})=>row.units.trim()));
    const unit=units.size>1?"Mixed units":Array.from(units)[0]||"Unit unspecified";
    if(transform==="derivative")return unit+"/s";
    if(transform==="log10")return "log₁₀ ("+unit+")";
    return unit;
  });
  function manual({auto,low,high,initial,exact}: typeof draft.x) {
    if (!auto) return {
      low:low===initial.low ? exact.low : low, high:high===initial.high ? exact.high : high,
    };
  }
  const invalid = $derived(axes.some(key => {
    const range = manual(draft[key]);
    return range && (!Number.isFinite(range.high-range.low) || range.high<=range.low);
  }));

  function valueRanges(value?: AxisRange) {
    const values = {...ranges.values};
    for (const i of options.linkValues ? graph.bands.keys() : [active]) {
      if (value) values[i] = value;
      else delete values[i];
    }
    return Object.keys(values).length ? values : undefined;
  }

  // View All fits once. Home resumes continuous auto-ranging on every plot.
  export function viewAll() {
    active=Math.min(active,graph.bands.length-1);
    const fitOptions: PlotOptions = {linkValues:options.linkValues};
    for(const [i] of graph.bands.entries()){
      const style = options[i];
      if(style)fitOptions[i]={...style,y:{...style.y,span:undefined}};
    }
    const fit = graphModel(rows,samples,combined,origin,width,graph.height,{},fitOptions,mode,comparison);
    const {low,high} = fit.bands[active].axis;
    ranges = {time:{low:fit.time.low,high:fit.time.high},values:valueRanges({low,high})};
  }

  export function configure() {
    active=Math.min(active,graph.bands.length-1);
    const style = options[active];
    linkValues = options.linkValues ?? false;
    opacity = style?.opacity ?? 100;
    transform = graph.bands[active].transform ?? "raw";
    reduction = style?.reduction ?? "peak";
    bucket = style?.bucket ?? 1;
    draft = {
      x:{...axisDraft(graph.time,!ranges.time,style?.x),pan:!!options.timeSpan},
      y:axisDraft(graph.bands[active].axis,!ranges.values?.[active],style?.y),
      points:style?.points ?? false, box:style?.box ?? false,
    };
    dialog.showModal();
  }

  function applyOptions() {
    const {x,y,points,box} = draft;
    const style = ({grid,inverted,mouse}: AxisOptions) => ({grid,inverted,mouse});
    const span = (axis:typeof x) => axis.auto && axis.pan ? axis.exact.high-axis.exact.low : undefined;
    options = {...options,timeSpan:span(x),linkValues,[active]:{
      x:{...style(x),visible:x.visible}, y:{...style(y),visible:y.visible,span:span(y)},
      points,box,opacity,transform,reduction,bucket,
    }};
    ranges = {time:manual(x),values:valueRanges(manual(y))};
    dialog.close();
  }

  // Each strip has its own Y range. The time axis is linked across all strips.
  function target(e: MouseEvent, matrix = plot.getScreenCTM()): Target | undefined {
    if (!matrix) return;
    const p = new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix.inverse());
    const x = (p.x-graph.left)/(graph.right-graph.left);
    const header=graph.bands.findIndex(b=>p.y>=b.header && p.y<b.header+b.headingHeight);
    if(header>=0)return {index:header};
    if (x>1) return;
    if (p.y>=graph.bottom && x>=0) return {index:graph.bands.length-1,x};
    if(graph.separateTime && x>=0){
      const index=graph.bands.findIndex(b=>p.y>b.base && p.y<=b.base+18);
      if(index>=0)return {index,x};
    }
    const index = graph.bands.findIndex(b => p.y>=b.top && p.y<=b.base);
    if (index<0) return;
    const {top,base} = graph.bands[index];
    return {index,x:x<0 ? undefined : x,y:(base-p.y)/(base-top)};
  }

  function navigate({index,x,y}: Target, dx: number, dy: number, sx = 1, sy = sx, keyboard = false) {
    const band = graph.bands[index];
    if (!band) return;
    if (y!==undefined) active = index;
    const next = {...ranges};
    const style = options[index];
    if (x!==undefined && (dx || sx!==1) && (keyboard || style?.x.mouse!==false))
      next.time = style?.x.inverted ? adjustAxis(graph.time,-dx,1-x,sx) : adjustAxis(graph.time,dx,x,sx);
    if (y!==undefined && (dy || sy!==1) && (keyboard || style?.y.mouse!==false))
      next.values = valueRanges(style?.y.inverted ?
        adjustAxis(band.axis,-dy,1-y,sy) : adjustAxis(band.axis,dy,y,sy));
    ranges = next;
  }

  function wheel(e: WheelEvent) {
    const hit = target(e);
    if (!hit || (hit.x===undefined && hit.y===undefined) || !plotted || !e.deltaY) return;
    e.preventDefault();
    // A standard Qt wheel notch is 120 eighths of a degree.
    const delta = e.deltaMode ? Math.sign(e.deltaY) : Math.max(-1,Math.min(1,e.deltaY/100));
    navigate(hit,0,0,1.02**(15*delta));
  }

  function start(e: PointerEvent) {
    suppressMenu = false;
    const matrix = plot.getScreenCTM();
    if (!plotted || !matrix || !e.isPrimary) return;
    const hit = target(e,matrix);
    if (!hit) return;
    const viewport = e.currentTarget as HTMLElement;
    viewport.focus({preventScroll:true});
    e.preventDefault();
    if(hit.y!==undefined || hit.x===undefined) active=hit.index;
    if(hit.x===undefined && hit.y===undefined)return;
    viewport.setPointerCapture(e.pointerId);
    const box = e.button===0 && hit.x!==undefined && hit.y!==undefined && !!options[active]?.box;
    drag = {target:hit,id:e.pointerId,measure:e.shiftKey&&e.button===0&&hit.x!==undefined,moved:false,zoom:e.button===2,box,x:e.clientX,y:e.clientY,scale:matrix.a};
  }

  function move(e: PointerEvent) {
    if (!drag || e.pointerId!==drag.id) return;
    const band = graph.bands[drag.target.index];
    if (!band) return;
    const dx = (e.clientX-drag.x)/drag.scale, dy = (e.clientY-drag.y)/drag.scale;
    if(Math.abs(dx)+Math.abs(dy)>1)drag.moved=true;
    if (drag.measure) {
      rectangle={x:graph.left+drag.target.x!*(graph.right-graph.left)+Math.min(dx,0),y:band.top,width:Math.abs(dx),height:band.base-band.top};
      return;
    }
    if (drag.box) {
      const left = graph.left + drag.target.x!*(graph.right-graph.left);
      const top = band.base - drag.target.y!*(band.base-band.top);
      const endX = Math.min(graph.right,Math.max(graph.left,left+dx));
      const endY = Math.min(band.base,Math.max(band.top,top+dy));
      rectangle = {x:Math.min(left,endX),y:Math.min(top,endY),width:Math.abs(endX-left),height:Math.abs(endY-top)};
      return;
    }
    if (!dx && !dy) return;
    drag.x = e.clientX; drag.y = e.clientY;
    if (drag.zoom) {
      suppressMenu = true;
      navigate(drag.target,0,0,1.02**-dx,1.02**dy);
    } else navigate(drag.target,-dx/(graph.right-graph.left),dy/(band.base-band.top));
  }

  function finish(e: PointerEvent) {
    if(!drag||drag.id!==e.pointerId)return;
    if(!drag.zoom && drag.target.x!==undefined && (drag.measure || !drag.moved)){
      const xs=graph.bands[drag.target.index]?.x;
      if(!xs?.length)return;
      const start=graph.left+drag.target.x*(graph.right-graph.left);
      function nearest(x:number){
        return xs.reduce((best,value,i)=>Math.abs(value-x)<Math.abs(xs[best]-x)?i:best,0);
      }
      if(drag.measure && drag.moved)inspect(nearest(start),nearest(start+(e.clientX-drag.x)/drag.scale));
      else if(drag.measure)inspect(point,nearest(start));
      else inspect(nearest(start),other);
      return;
    }
    if (!drag.box || !rectangle) return;
    const {x,y,width,height} = rectangle;
    const {base,top} = graph.bands[active];
    const sx = graph.right-graph.left, sy = base-top;
    const dx = (x-graph.left)/sx, dy = (base-y-height)/sy;
    // With inverted axes the low edge is measured from the opposite corner.
    const hit = {index:active,x:0,y:0};
    navigate(hit,width>2 ? dx : 0,height>2 ? dy : 0,width>2 ? width/sx : 1,height>2 ? height/sy : 1);
  }

  function keys(e: KeyboardEvent) {
    if (!plotted || e.ctrlKey || e.metaKey || e.altKey) return;
    const hit = {index:Math.min(active,graph.bands.length-1),x:.5,y:.5};
    const shift = (x:number,y:number,zoom=1) => navigate(hit,x,y,zoom,zoom,true);
    switch(e.key) {
      case "Home": ranges = {}; break;
      case "=": case "+": shift(0,0,1.02**-15); break;
      case "-": shift(0,0,1.02**15); break;
      case "ArrowLeft": shift(-.1,0); break;
      case "ArrowRight": shift(.1,0); break;
      case "ArrowUp": shift(0,.1); break;
      case "ArrowDown": shift(0,-.1); break;
      default: return;
    }
    e.preventDefault();
  }
</script>

<span id="logger-plot-help" hidden>Use the arrow keys to pan, plus and minus to zoom and Home to fit. Shared plots use matching channel symbols. Choose Split by channel for a separate plot per channel.</span>
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (This is a custom keyboard-navigable plot.) -->
<div class="viewport" hidden={!plotted} bind:clientWidth bind:clientHeight style:min-height={graph.minimum/12+"em"}
  role="application" tabindex="0" aria-label="Graph navigation"
  aria-describedby="logger-plot-help"
  title="Click for A · Shift+click for B · Shift+drag for interval · Drag to pan · Wheel to zoom · Home to fit"
  onwheel={wheel} onpointerdown={start} onpointermove={move} onpointerup={finish}
  onlostpointercapture={()=>{drag=undefined;rectangle=undefined;}}
  onkeydown={keys} oncontextmenu={e=>{
    e.preventDefault();
    active = target(e)?.index ?? Math.min(active,graph.bands.length-1);
    if(!suppressMenu)menu(e);
    suppressMenu=false;
  }}>
  <span class="measure" bind:clientWidth={em}></span>
  <svg bind:this={plot} data-testid="logger-plot" role="img"
    aria-label={"Selected channels by "+(graph.byIndex?"sample index":"elapsed time in seconds")+", "+(combined || options.linkValues ? "shared value axis" : "independent value axes")}
    viewBox={"0 0 "+width+" "+graph.height} fill={theme.dim} font-size="12" font-family="Segoe UI, sans-serif">
    {#snippet symbol(x:number,y:number,index:number,stroke:string,key:boolean)}
      <rect class={key?"key-marker":"trace-marker"} x={x-5} y={y-5} width="10" height="10" fill={key?theme.bar:theme.bg}/>
      {#each symbols[index%symbols.length] as [x1,y1,x2,y2]}
        <line x1={x+x1} y1={y+y1} x2={x+x2} y2={y+y2} {stroke} stroke-width="1.75"/>
      {/each}
    {/snippet}
    <rect width="100%" height="100%" fill={theme.bg}/>
    {#each grid as {x1,x2,y1,y2}}
      <line class="grid-line" {x1} {x2} {y1} {y2} stroke={theme.line}/>
    {/each}
    {#each graph.bands as band,i}
      <line class="value-axis" x1={graph.left} x2={graph.left} y1={band.top} y2={band.base} stroke={theme.dim}/>
      {#if graph.separateTime || i===graph.bands.length-1}
        <line x1={graph.left} x2={graph.right} y1={band.base} y2={band.base} stroke={theme.dim}/>
      {/if}
      <!-- A nested viewport clips traces in both the display and static export. -->
      <svg x={graph.left} y={band.top} width={graph.right-graph.left} height={band.base-band.top} opacity={(options[i]?.opacity ?? 100)/100}
        viewBox={[graph.left,band.top,graph.right-graph.left,band.base-band.top].join(" ")}>
        {#if other!==undefined && Number.isFinite(band.x[other])}
          <rect x={Math.min(band.x[point],band.x[other])} y={band.top}
            width={Math.abs(band.x[point]-band.x[other])} height={band.base-band.top} fill={theme.cursor} opacity=".1"/>
          <line class="cursor-b" x1={band.x[other]} x2={band.x[other]} y1={band.top} y2={band.base} stroke={theme.warning} stroke-width="1.5"/>
        {/if}
        {#each band.traces as trace}
          {@const limit=thresholds.get(trace.row.id)}
          {#if limit && limit.units===trace.row.units && Number.isFinite(trace.mark(limit.value))}
            <line class="threshold" x1={graph.left} x2={graph.right} y1={trace.mark(limit.value)} y2={trace.mark(limit.value)} stroke={band.traces.length>1?color(trace.row):theme.focus} stroke-dasharray="4 3"/>
          {/if}
          {#if trace.reference}
            <path class="reference" d={trace.reference} stroke={color(trace.row)} fill="none" stroke-dasharray="7 4" stroke-width="1.6" opacity=".75"/>
          {/if}
          {#if trace.referencePoints}
            <path class="reference-points" d={trace.referencePoints} stroke={color(trace.row)} fill="none" stroke-width="1.3"/>
          {/if}
          <path d={trace.path} stroke={color(trace.row)} fill="none" stroke-width="1.7"/>
          {#if trace.points}<path class="points" d={trace.points} fill={color(trace.row)}/>{/if}
        {/each}
        {#if band.traces.length>1}
          {#each band.traces as trace,j}
            {#if trace.marker}
              {@render symbol(trace.marker.x,trace.marker.y,j,color(trace.row),false)}
            {/if}
          {/each}
        {/if}
      </svg>
      {#if band.x[point]>=graph.left && band.x[point]<=graph.right}
        <line class="cursor" x1={band.x[point]} x2={band.x[point]} y1={band.top} y2={band.base} stroke={theme.cursor} stroke-width="1.5"/>
      {/if}
      <rect class="plot-heading" x="0" y={band.header} {width} height={band.headingHeight} fill={theme.bar}/>
      {#if i>0}<line x1="0" x2={width} y1={band.header} y2={band.header} stroke={theme.line}/>{/if}
      {#each band.traces as {row},j}
        {@const start=keyX(j)}
        {@const y=keyY(band.header,j)}
        <line class="plot-key" x1={start} x2={start+18} y1={y} y2={y} stroke={color(row)} stroke-width="3"/>
        {#if band.traces.length>1}{@render symbol(start+9,y,j,color(row),true)}{/if}
      {/each}
    {/each}
    {#each ticks as {x,y,anchor}}
      {#if anchor==="end"}
        <line x1={graph.left} x2={graph.left+5} y1={y-4} y2={y-4} stroke={theme.dim}/>
      {:else}
        <line x1={x} x2={x} y1={y-14} y2={y-19} stroke={theme.dim}/>
      {/if}
    {/each}
    <text x={width/2} y={graph.height-6} text-anchor="middle">{graph.byIndex ? "Sample" : origin ? "Elapsed time (s)" : "time (s)"}</text>
    {#if rectangle}
      <rect {...rectangle} fill="none" stroke={theme.focus}/>
    {/if}
  </svg>
  {#each labels as {value,x,y,anchor,color,mono}}
    <span class="label" class:tick={typeof value==="number"} class:legend-label={typeof value==="string"}
      class:mono data-anchor={anchor} style:color style:left={100*x/width+"%"} style:top={100*(y-4)/graph.height+"%"}>{value}</span>
  {/each}
</div>

<dialog bind:this={dialog} aria-label="Plot options">
  <div class="options">
    <strong>{combined ? "Combined plot" : graph.bands[active]?.traces.map(t=>t.row.name).join(" · ")}</strong>
    <div class="axes">
      {#each axes as key}
        <fieldset>
          <legend>{key.toUpperCase()} axis</legend>
          <div class="dimension">{key==="y"?valueUnits:graph.byIndex?"Sample index":"Elapsed time (s)"}</div>
          <label><input type="checkbox" bind:checked={draft[key].auto}/>Auto</label>
          <label>Minimum<input type="number" step="any" disabled={draft[key].auto} bind:value={draft[key].low}/></label>
          <label>Maximum<input type="number" step="any" disabled={draft[key].auto} bind:value={draft[key].high}/></label>
          <label title="Center on the readings and keep the current range width">
            <input type="checkbox" disabled={!draft[key].auto} bind:checked={draft[key].pan}/>Auto pan only
          </label>
          <label title={key==="x" ? "Fit time within the manual value range" : "Fit values within the visible time range"}>
            <input type="checkbox" disabled={!draft[key].auto} bind:checked={draft[key].visible}
              onchange={e=>{if(e.currentTarget.checked) draft[key==="x" ? "y" : "x"].visible=false;}}/>Visible data only
          </label>
          <label><input type="checkbox" bind:checked={draft[key].inverted}/>Invert axis</label>
          <label><input type="checkbox" bind:checked={draft[key].mouse}/>Mouse enabled</label>
          <label><input type="checkbox" bind:checked={draft[key].grid}/>Grid</label>
        </fieldset>
      {/each}
    </div>
    <div class="display">
      <label><input type="checkbox" bind:checked={draft.points}/>Show points</label>
      <label><input type="checkbox" bind:checked={draft.box}/>Zoom rectangle on left drag</label>
      {#if !combined}<label><input type="checkbox" bind:checked={linkValues}/>Link Y axes</label>{/if}
      <label>Transform<select bind:value={transform}>
        <option value="raw">None</option><option value="log10">Log₁₀ (positive only)</option>
        <option value="derivative" disabled={graph.byIndex}>Rate per second</option>
      </select></label>
      <label>Downsample<select bind:value={bucket}>
        {#each [1,2,4,8,16] as n}<option value={n}>{n===1 ? "Off" : n+"×"}</option>{/each}
      </select></label>
      <label>Method<select bind:value={reduction} disabled={bucket===1}>
        <option value="peak">Peak</option><option value="mean">Average</option><option value="sample">Subsample</option>
      </select></label>
      <label>Opacity<input type="range" min="0" max="100" bind:value={opacity}/>{opacity}%</label>
    </div>
    <small>Cursor values and CSV keep the original readings.</small>
  </div>
  {#if invalid}<p role="alert">Enter a maximum greater than the minimum.</p>{/if}
  <div class="actions">
    <button onclick={()=>dialog.close()}>Cancel</button>
    <button class="primary" onclick={applyOptions} disabled={invalid}>Apply</button>
  </div>
</dialog>

<style>
  .viewport { position:relative; flex:1 0 auto; min-width:22em }
  .measure { position:absolute; width:1em; pointer-events:none }
  .viewport>svg { position:absolute; inset:0; width:100%; height:100% }
  .label { position:absolute; transform:translateY(-50%); font:1em/1 var(--ui); color:var(--dim); pointer-events:none; white-space:nowrap }
  .tick { font-size:0.91667em }
  .tick,.mono { font-family:var(--mono);font-variant-numeric:tabular-nums }
  [data-anchor="middle"] { transform:translate(-50%,-50%) }
  [data-anchor="end"] { transform:translate(-100%,-50%) }
  dialog { width:36em }
  dialog[open] { display:flex; flex-direction:column }
  .options { overflow:auto; min-height:0 }
  .axes,.display,.actions { display:flex; flex-wrap:wrap; gap:var(--space-3); margin-top:var(--space-3) }
  fieldset { flex:1 1 14em; min-width:0; border:0; margin:0; padding:var(--space-2); background:var(--bg); border-radius:var(--radius) }
  legend { font-weight:600; padding-inline:var(--space-1) }
  .dimension { color:var(--dim); overflow-wrap:anywhere }
  dialog label { display:flex; gap:var(--space-2); align-items:center; margin:var(--space-1) 0; min-height:var(--control-sm) }
  input { accent-color:var(--accent); margin:0 }
  input[type=checkbox] { width:var(--icon-md);height:var(--icon-md) }
  label:has(input[type=checkbox]:enabled) {cursor:pointer}
  button,input[type=number],input[type=range],select { min-height:var(--control-sm) }
  input[type=number] { background:var(--panel); color:inherit; border:1px solid var(--input-line);
    padding:var(--space-1); border-radius:var(--radius); font:1em var(--mono);font-variant-numeric:tabular-nums; width:8em; margin-left:auto; min-width:0 }
  input:disabled { color:var(--dim) }
  .actions { justify-content:flex-end; gap:var(--space-2) }
  .actions button { min-width:6em }
  p { color:var(--focus); margin:var(--space-2) 0 0 }
</style>
