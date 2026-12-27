import {scaleLabels} from "./numeric.ts";
import {coarseTicks} from "./surface.ts";

export type Row = {
  id: string; name: string; units: string; options: string[]; discrete: boolean;
  decimals: number; min: number | null; max: number | null; problem: string | null;
  data_range: [number, number] | null; gauge_range: [number, number] | null;
  trace?: [sequence: number, timestamp: number, value: number][];
};
export type Entry = { id: string; units: string; livedata: boolean; graph: boolean; dash: boolean };
export type Sample = { sequence?: number; timestamp_ms: number; values: Record<string, number> };
export type CaptureStatus = {timing:boolean; readings:number; finished:string|null};
export type View = {
  session:number;elapsed_ms:number;
  capture:CaptureStatus|null; capture_csv?:string;
  port: string | null; connecting: boolean; stale: boolean; rate_hz: number | null;
  source: string; csv_warning:string|null; ecu: string; connected: boolean; playing: boolean; ended: boolean;
  mode: "auto" | "batch" | "memory"; polling: string;
  rows: Row[]; entries: Entry[]; samples: Sample[]; retained: number; count: number; total: number | null;
  graph_origin: number | null;
  overlay: Record<string,Record<string,number>>;
  outputs: string[];
  log_dir: string | null; recording_path: string | null; recording_error: string | null; waiting: boolean;
  trigger: [string, Gauge["threshold"]] | null;
  recording: boolean; armed: boolean; recorded: number; path: string | null; notice: string; error: string;
};
// F12 preserves the original rotation. The extra styles are available in the meter menu.
export const cycle = ["Digital", "Needle", "Horizontal", "Vertical", "Trend"] as const;
export const styles = [...cycle, "Tachometer", "Deviation", "Dual", "Switch"] as const;
export type Dashboard={preset:string;order:string[];favorites:string[];sizes:Record<string,string>;paired:Record<string,string>};
export const defaultDashboard:Dashboard={preset:"Cockpit",order:[],favorites:[],sizes:{},paired:{}};
export function gaugeStyle(row:Row,preset:string):Gauge["style"]{
  if(row.discrete)return "Switch";
  if(preset==="Cockpit"){
    if(/^(rpm|r\/min)$/i.test(row.units))return "Tachometer";
    if(row.units==="%")return "Horizontal";
    if(/(g\/s|kg\/h|lambda|afr)/i.test(row.units))return "Trend";
    if(/intake|pressure/i.test(row.name))return "Needle";
  }
  return "Digital";
}
export type Gauge = { style: typeof styles[number]; threshold: { below: boolean; value: number; units: string } };
const colors=["#3da8dc","#ffbd5b","#67d4a4","#c2a3ff","#4dd0e1","#ff8e98","#eb95d3","#adc466"];
const dayColors=["#006593","#945000","#197046","#6640a4","#00737e","#a62741","#94306c","#526b0d"];
const known=new Map(["RPM","ECT","LOAD","IAT","MAF","S1","P13","P9"].map((id,i)=>[id,i]));
for(const [i,id] of ["P8","P2","E2","P11","P12","P58"].entries())known.set(id,i);

export function channelColor(id:string,light=false){
  const i=known.get(id)??Array.from(id).reduce((n,c)=>(n*31+c.charCodeAt(0))>>>0,0);
  return (light?dayColors:colors)[i%colors.length];
}

export function reading(sample: Sample | undefined, id: string) {
  const value = sample?.values[id];
  return typeof value === "number" ? value : undefined;
}

// The cursor visits each retained acquisition once. A channel can have a shorter
// trace after selection or reach further back than the last 200 shared samples.
export function graphSamples(view: View): Sample[] {
  if (!view.rows.some(row => row.trace)) return view.samples;
  const selected = new Set(view.entries.filter(e=>e.graph).map(e=>e.id));
  const times = new Map<number,Sample>();
  const start = view.count-view.samples.length;
  function add(id:string, sequence:number, timestamp_ms:number, value:number) {
    let sample = times.get(sequence);
    if (!sample) {
      sample = {sequence,timestamp_ms,values:Object.create(null)};
      times.set(sequence,sample);
    }
    sample.values[id] = value;
  }
  for (const {id,trace} of view.rows) {
    if (!selected.has(id)) continue;
    if (trace) {
      for (const [sequence,ms,value] of trace) add(id,sequence,ms,value);
    } else {
      view.samples.forEach((sample,i)=>add(id,start+i,sample.timestamp_ms,sample.values[id]));
    }
  }
  return [...times.values()].sort((a,b)=>a.sequence!-b.sequence!);
}

function trace(points: (number | undefined)[], x: number[], y: (value: number) => number,step=false,spark=false) {
  const commands: string[] = [];
  let segment = false;
  for (const [i, v] of points.entries()) {
    if (v === undefined) {
      segment = false;
      continue;
    }
    // Preserve both ends of a flat run and all gaps. The cursor still visits every sample.
    if (v === points[i-1] && v === points[i+1]) continue;
    if(step && segment)commands.push("H",x[i].toFixed(2),"V",y(v).toFixed(2));
    else commands.push(segment ? "L" : "M", x[i].toFixed(2), " ", y(v).toFixed(2));
    // A round cap on a zero-length stroke draws an isolated Trend reading.
    // The final sample already has its own marker.
    if(spark && !segment && i<points.length-1 && points[i+1]===undefined)commands.push("h0");
    segment = true;
  }
  return commands.join("");
}

// A lone SVG move draws nothing. Use squares for the main trace and diamonds
// for the reference, without joining isolated samples across a gap.
function markers(values:(number|undefined)[],xs:number[],y:(value:number)=>number,all:boolean,reference:boolean) {
  let path="";
  for(let i=0;i<values.length;i++){
    const v=values[i];
    if(v===undefined || !all && (values[i-1]!==undefined || values[i+1]!==undefined))continue;
    path+="M"+(xs[i]-(reference?0:1.5)).toFixed(2)+" "+(y(v)-(reference?3:1.5)).toFixed(2)
      +(reference?"l3 3 -3 3 -3 -3Z":"h3v3h-3Z");
  }
  return path;
}

export function series(row: Row, _index: number, view: View, field: "livedata" | "dash" | "graph", trend: boolean) {
  const samples = view.samples;
  const latest = reading(samples.at(-1), row.id);
  const quality = row.problem ? "Unavailable" : !view.connected || view.stale ? "Stale" : !samples.length ? "Waiting" :
    latest === undefined ? "Missing" : "";
  const value = quality ? undefined : latest;
  const points = field === "graph" && row.trace ? row.trace.map(p=>p[2]) :
    field === "graph" || trend ? samples.map(s => reading(s, row.id)) : [];
  const values = field === "graph" ? points.filter(v => v !== undefined) : [];
  const bounds = field === "livedata" ? row.data_range : field === "dash" ? row.gauge_range :
    values.length ? [Math.min(...values), Math.max(...values)] : null;
  const [min, max] = bounds ?? [];
  // CSV readings can carry extra places. A channel's display format stays
  // fixed as its observed range grows or resets.
  const precise = view.total != null;
  // Only gauges use the limits supplied by the channel definition.
  const defined=row.min!=null && row.max!=null && row.min<row.max;
  const flat=!defined && min!=null && min===max;
  const scaleKind=defined?"Defined":flat?"Constant":"Observed";
  // A single observed level has no span. Include zero instead of making
  // the sole reading the bottom of an invented one-unit range.
  const low = row.min ?? (flat?Math.min(0,min):min) ?? 0;
  const high = row.max ?? (flat?Math.max(0,max):max) ?? 1;
  const range = high > low ? high - low : 1;
  const fraction = (v: number) => Math.max(0, Math.min(1, (v - low) / range));
  let path = "";
  if (trend && samples.length) {
    const start = samples[0].timestamp_ms;
    const span = samples.at(-1)!.timestamp_ms - start;
    const xs = samples.map((s,i) => 20 + 760 * (span ? (s.timestamp_ms-start)/span : i/Math.max(1,samples.length-1)));
    path = trace(points, xs, v => 320 - fraction(v) * 290,row.discrete,true);
  }
  return {
    ...row, min, max, low, scaleKind, high:low+range, fractionOf:fraction, value, quality, points, path, color: channelColor(row.id),
    definition:row.min!=null&&row.max!=null?[row.min,row.max]:null,
    fraction: value === undefined ? undefined : fraction(value),
    format(v?:number, extra=false) {
      if (v==null) return "—";
      const text=v.toFixed(row.decimals);
      const rounded=Number(text);
      if(v===rounded || !(precise || extra || rounded===0))return text;
      // Suppress arithmetic noise in derived statistics and conversions.
      return String(Number(v.toPrecision(12)));
    },
  };
}

export type Series = ReturnType<typeof series>;

export type AxisRange = { low: number; high: number };
export type Interval={session:number;first:number;last:number;units:[string,string][]};
export type AnalysisSource={session:number;count:number;interval?:Interval};
export type CorrectionMessage={kind:"maf"|"injector";source:AnalysisSource;request:object};
export type AnalysisTarget="Dyno"|"AFR"|"MAF"|"Injector";
export type AnalysisSelection={interval:Interval;fromMs:number;toMs:number;source:string};

export function isRecordingSelection(view:View,selection?:AnalysisSelection) {
  return view.total!==null && selection?.interval.session===view.session;
}
export type Overview={samples:Sample[];units:[string,string][];count:number;origin:number;csv_warning:string|null};
export function sampleAxis(samples:Sample[],comparison?:Overview) {
  const tied=(rows:Sample[])=>rows.length>1 && rows[0].timestamp_ms===rows.at(-1)!.timestamp_ms;
  return tied(samples) || !!comparison && tied(comparison.samples);
}
export type Statistic={id:string;count:number;min:number|null;max:number|null;mean:number|null};
export type GraphMode="Split"|"Grouped"|"Combined"|"Normalized"|"Compare";

function compatible(a:Series,b:Series){
  if(!a.units || a.units!==b.units || a.discrete!==b.discrete)return false;
  if(!a.definition||!b.definition)return !a.definition&&!b.definition;
  const [x,y]=a.definition,[u,v]=b.definition;
  const ratio=(y-x)/(v-u);
  return ratio>=.25 && ratio<=4 && x<=v && y>=u;
}
function groupRows(rows:Series[],mode:GraphMode){
  if(mode==="Combined"||mode==="Normalized")return [rows];
  if(mode!=="Grouped")return rows.map(r=>[r]);
  const bands:Series[][]=[];
  for(const row of rows){
    const band=bands.find(group=>group.every(r=>compatible(r,row)));
    if(band)band.push(row);else bands.push([row]);
  }
  return bands;
}
export type PlotRanges = { time?: AxisRange; values?: Record<number, AxisRange> };
export type AxisOptions = { grid: boolean; inverted: boolean; mouse: boolean; visible?: boolean; span?: number };
type PlotStyle = {
  x: AxisOptions; y: AxisOptions; points: boolean; box: boolean; opacity?: number;
  transform?: "raw" | "log10" | "derivative"; reduction?: "sample" | "mean" | "peak"; bucket?: number;
};
export type PlotOptions = Record<number, PlotStyle> & {timeSpan?: number; linkValues?: boolean};

export function graphCsv(rows: Series[], samples: Sample[]) {
  const fields = rows.map(r => '"' + (r.name+" ["+r.id+"] ("+r.units+")").replaceAll('"','""') + '"');
  const lines = samples.map(s => [s.timestamp_ms/1000,...rows.map(r=>reading(s,r.id))].join(","));
  return [["time (s)",...fields].join(","),...lines,""].join("\r\n");
}

// Display processing never replaces the readings used by the cursor or recorder.
function displayPoints(points: Series["points"], times: number[], style?: PlotStyle) {
  let values = points;
  if (style?.transform === "log10") {
    values = values.map(v=>v !== undefined && v>0 ? Math.log10(v) : undefined);
  } else if (style?.transform === "derivative") {
    values = values.map((v,i)=>{
      const previous = points[i-1], dt = times[i]-times[i-1];
      return v!==undefined && previous!==undefined && dt>0 ? (v-previous)/dt : undefined;
    });
  }
  const size = style?.bucket ?? 1;
  if (size<=1) return {values,times};
  const reduced: typeof values = [], x: number[] = [];
  for (let i=0;i<values.length;) {
    const start=i;
    if (values[i]===undefined) {
      reduced.push(undefined);
      x.push(times[i++]);
      continue;
    }
    let low=i, high=i, sum=0;
    while (i<start+size && values[i]!==undefined) {
      if (values[i]!<values[low]!) low=i;
      if (values[i]!>values[high]!) high=i;
      sum+=values[i++]!;
    }
    if (style?.reduction==="peak" && low!==high) {
      const a=Math.min(low,high), b=Math.max(low,high);
      reduced.push(values[a],values[b]);
      x.push(times[a],times[b]);
    } else if (style?.reduction==="mean") {
      reduced.push(sum/(i-start));
      x.push((times[start]+times[i-1])/2);
    } else {
      reduced.push(values[start]);
      x.push(times[start]);
    }
  }
  return {values:reduced,times:x};
}

// Shift by a fraction of the span, scaling around a fixed data point under the pointer.
export function adjustAxis(axis: AxisRange, shift: number, anchor = .5, factor = 1): AxisRange {
  const span = axis.high - axis.low;
  const low = axis.low + span * (shift + anchor * (1-factor));
  const high = low + span * factor;
  // Keep enough precision for distinct ticks (coarseTicks rounds to ten digits).
  if (!Number.isFinite(high-low) || high-low <= Math.abs(low)*1e-8) return axis;
  return { low, high };
}

// As in the Qt graph, fit the visible values with 2–10% padding and room for the line.
function graphAxis(min: number, max: number, size: number, manual?: AxisRange, span?: number) {
  const padding = Math.min(0.1, Math.max(0.02, 1 / Math.sqrt(size)));
  const margin = min === max ? 0.5 : (max - min) * (padding + 1 / size);
  const center = min/2 + max/2;
  const low = manual?.low ?? (span ? center-span/2 : min-margin);
  const high = manual?.high ?? (span ? center+span/2 : max+margin);
  return { low, high, fraction: (value: number) => (value - low) / (high - low) };
}

export function graphModel(rows: Series[], samples: Sample[], combined: boolean, origin: number,
                           width: number, height: number, ranges: PlotRanges = {}, options: PlotOptions = {},
                           mode:GraphMode=combined?"Combined":"Split",comparison?:Overview) {
  // Each strip owns its legend. Leave room for endpoint ticks on both sides.
  const columns = Math.max(1, Math.floor(width / 288));
  const seriesGroups=groupRows(rows,mode);
  const headers=seriesGroups.map(group=>Math.ceil(group.length/columns)*20+4);
  const gap=7;
  // Independently inverted strips need their own time scales.
  const separateTime=seriesGroups.some((_,i)=>!!options[i]?.x.inverted!==!!options[0]?.x.inverted);
  const timeHeight=separateTime?18:0;
  const headerHeight=headers.reduce((sum,h)=>sum+h+2*gap,0)-gap+timeHeight*(headers.length-1);
  const minimum=headerHeight+38+(seriesGroups.length===1?92:44*seriesGroups.length);
  height = Math.max(height, minimum);
  const margin = 54, right = width - 16, bottom = height - 38;
  const times = samples.map(s => (s.timestamp_ms - origin) / 1000);
  // Distinguish individual records even in a file where every timestamp is equal.
  const other=mode==="Compare"?comparison:undefined;
  const byIndex = sampleAxis(samples,other);
  const timeline = byIndex ? samples.map((s,i)=>s.sequence??i) : times;
  const slots = samples[0]?.sequence === undefined ? undefined : new Map(samples.map((s,i)=>[s.sequence,i]));
  const otherTimes=other?.samples.map((s,i)=>byIndex?s.sequence??i:(s.timestamp_ms-other.origin)/1000);
  const units=new Map(other?.units);
  // A saved rate transform cannot use sample numbers as seconds.
  const styles=seriesGroups.map((_,i)=>byIndex && options[i]?.transform==="derivative"
    ? {...options[i],transform:"raw" as const} : options[i]);
  const groups=seriesGroups.map((group,i)=>group.map(row=>{
    let points=row.points, t:number[];
    if(row.trace){
      // Sparse history retains only actual readings. One display-only break per
      // skipped sequence keeps lines, rates and buckets from spanning the gap.
      points=[];
      t=[];
      for(const [i,[n,,value]] of row.trace.entries()){
        const time=timeline[slots!.get(n)!];
        if(i && n>row.trace[i-1][0]+1){
          points.push(undefined);
          t.push(time);
        }
        points.push(value);
        t.push(time);
      }
    }else t=timeline.length===points.length ? timeline : timeline.slice(-points.length);
    const line=displayPoints(points,t,styles[i]);
    const reference=other&&otherTimes&&units.get(row.id)===row.units
      ?displayPoints(other.samples.map(s=>reading(s,row.id)),otherTimes,styles[i]):undefined;
    let scale=(v:number)=>v;
    if(mode==="Normalized"){
      const values=line.values.filter(v=>v!==undefined);
      const min=Math.min(...values),span=Math.max(...values)-min;
      // A constant trace can be centered, but a warning has no meaningful
      // normalized position without a measured span.
      scale=v=>span>0?100*(v-min)/span:NaN;
      line.values=line.values.map(v=>v===undefined?undefined:span>0?scale(v):50);
    }
    return {row,...line,reference,scale};
  }));
  let start=Infinity, end=-Infinity;
  if (!ranges.time) groups.forEach((group,i)=>{
    const range=ranges.values?.[i];
    if (!options[i]?.x.visible || !range) return;
    for (const main of group) for(const line of main.reference?[main,main.reference]:[main])line.values.forEach((v,j)=>{
      if (v===undefined || v<range.low || v>range.high) return;
      start=Math.min(start,line.times[j]);
      end=Math.max(end,line.times[j]);
    });
  });
  const first=timeline[0]??otherTimes?.[0]??0,last=timeline.at(-1)??otherTimes?.at(-1)??0;
  const time = graphAxis(start<=end ? start : Math.min(first,otherTimes?.[0]??first),
    start<=end ? end : Math.max(last,otherTimes?.at(-1)??last),
    right-margin, ranges.time, options.timeSpan);
  const limits = groups.map((group,i)=>{
    let min=Infinity, max=-Infinity, lo=Infinity, hi=-Infinity;
    const visible = options[i]?.y.visible;
    for (const main of group) for(const line of main.reference?[main,main.reference]:[main])line.values.forEach((v,j)=>{
      if (v===undefined) return;
      min=Math.min(min,v);
      max=Math.max(max,v);
      if (visible && line.times[j]>=time.low && line.times[j]<=time.high) {
        lo=Math.min(lo,v);
        hi=Math.max(hi,v);
      }
    });
    return lo<=hi ? {min:lo,max:hi} : {min,max};
  });
  const linked = options.linkValues && {
    min:Math.min(...limits.map(l=>l.min)),max:Math.max(...limits.map(l=>l.max)),
  };
  const step=(bottom-headerHeight)/groups.length;
  // Automatic padding can produce long decimal endpoints. Shorten the text
  // without moving the ticks, and make room if a tight zoom needs more digits.
  let left=margin;
  const scales=limits.map((range,i)=>{
    const {min,max}=linked || range;
    const axis=graphAxis(min<=max?min:0,min<=max?max:1,step,ranges.values?.[i],
      linked?options[0]?.y.span:options[i]?.y.span);
    const values=coarseTicks(axis.low,axis.high,Math.max(2,Math.floor(step/24)),false);
    const labels=scaleLabels(values);
    for(const text of labels)left=Math.max(left,7*text.length+6);
    return {axis,ticks:values.map((value,j)=>({value,label:Number(labels[j])}))};
  });
  const position = (v: number) => left + time.fraction(v) * (right-left);
  const x = timeline.map(position);
  let offset=0;
  const bands = groups.map((group, i) => {
    const header=offset;
    const headingHeight=headers[i],top=header+headingHeight+gap,base=top+step;
    offset=base+gap+timeHeight;
    const style = styles[i];
    const xs = style?.x.inverted ? x.map(p => left+right-p) : x;
    const {axis,ticks}=scales[i];
    const y = style?.y.inverted ? (v: number) => top + axis.fraction(v)*(base-top)
      : (v: number) => base - axis.fraction(v)*(base-top);
    const traces = group.map(({row,values,times,reference,scale},index) => {
      const project=(t:number)=>style?.x.inverted ? left+right-position(t) : position(t);
      const positions = times===timeline ? xs : times.map(project);
      const comparisonX = reference?.times.map(project);
      const points=markers(values,positions,y,!!style?.points,false);
      const referencePoints=reference && comparisonX && markers(reference.values,comparisonX,y,!!style?.points,true);
      const stepped=row.discrete&&(!style?.transform||style.transform==="raw");
      const mark=(v:number)=>style?.transform==="derivative"?NaN:y(scale(style?.transform==="log10"?Math.log10(v):v));
      const compare=reference&&comparisonX&&trace(reference.values,comparisonX,y,stepped);
      // Place one identifying symbol per overlaid trace, at a real displayed
      // point. Stagger the targets so coincident lines can still be identified.
      let marker:{x:number;y:number}|undefined;
      if(group.length>1){
        const target=left+(right-left)*(index+1)/(group.length+1);
        let nearest=-1,distance=Infinity;
        for(let j=0;j<values.length;j++){
          const x=positions[j],v=values[j],d=Math.abs(x-target);
          if(v===undefined || !(x>=left && x<=right && d<distance))continue;
          const ordinate=y(v);
          if(!(ordinate>=top && ordinate<=base))continue;
          nearest=j;
          distance=d;
        }
        if(nearest>=0)marker={x:positions[nearest],y:y(values[nearest]!)};
      }
      return {row,path:trace(values,positions,y,stepped),points,reference:compare,referencePoints,mark,marker};
    });
    return { header,headingHeight,top,base,axis,ticks,y,x:xs,traces,transform:style?.transform };
  });
  return { bands, x, times, time, byIndex, separateTime, position, left, right, bottom, columns, minimum, height };
}

export type PlotLabel = {
  value: string | number; x: number; y: number; anchor: "start" | "middle" | "end";
  color?: string; mono?: boolean;
};

export function exportPlot(svg: SVGSVGElement, labels: PlotLabel[]): string {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  for (const attr of ["role", "aria-label", "class", "data-testid"]) clone.removeAttribute(attr);
  clone.setAttribute("width", "1200");
  const { width, height } = svg.viewBox.baseVal;
  clone.setAttribute("height", String(Math.ceil(height * 1200 / width)));
  clone.querySelectorAll("*").forEach(node => node.removeAttribute("class"));
  for (const {value,x,y,anchor,color,mono} of labels) {
    const label = document.createElementNS(svg.namespaceURI, "text");
    label.setAttribute("x", String(x));
    label.setAttribute("y", String(y));
    if (typeof value === "number") label.setAttribute("font-size", "11");
    if (color) label.setAttribute("fill", color);
    if (mono || typeof value === "number") label.setAttribute("font-family", "JetBrains Mono, Consolas, monospace");
    label.setAttribute("text-anchor", anchor);
    label.textContent = String(value);
    clone.append(label);
  }
  return new XMLSerializer().serializeToString(clone);
}
