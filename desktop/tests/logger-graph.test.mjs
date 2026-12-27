import {test} from "node:test";
import assert from "node:assert/strict";
import {adjustAxis, graphModel, graphSamples, series, graphCsv} from "../src/logger.ts";

const rows = [
  {id:"RPM", min:0, max:7500, decimals:0},
  {id:"ECT", min:0, max:130, decimals:0}
];
function model(samples, combined, width=810, height=544, ranges) {
  const view = {samples, connected:true};
  const lines = rows.map((row,i)=>series(row,i,view,"graph",false));
  return graphModel(lines,samples,combined,120000,width,height,ranges);
}

test("small nonzero readings remain distinct from zero and missing values",()=>{
  const row=series({id:"P4",units:"V",decimals:3},0,{connected:true,samples:[]},"dash",false);
  assert.equal(row.format(0),"0.000");
  assert.equal(row.format(undefined),"—");
  for(const n of [.00001,-.00001,1e-15,-1.2e-18])assert.equal(Number(row.format(n)),n);
});

test("nearby CSV values stay distinct in every view, including an interval within a wider capture",()=>{
  const data=[0,1.0001,1.0002,2].map((P4,i)=>({timestamp_ms:i,values:{P4}}));
  for(const field of ["livedata","dash","graph"]){
    const row=series({id:"P4",decimals:3,gauge_range:[1.0001,1.0002],data_range:[1.0001,1.0002]},0,
      {connected:true,samples:data,total:4},field,false);
    assert.equal(row.format(1.0001),"1.0001");
    assert.equal(row.format(1.0002),"1.0002");
    assert.equal(row.format(1),"1.000");
    assert.equal(row.format(1.00015),"1.00015");
  }
});

test("a comparison shares one honest clock including missing primary samples and a tied reference",()=>{
  const sample=(timestamp_ms,sequence)=>({timestamp_ms,sequence,values:{RPM:1000+sequence}});
  const compare=(samples,other,options={})=>{
    const row=series({...rows[0],units:"rpm"},0,{samples},"graph",false);
    return graphModel([row],samples,false,0,600,240,{},options,"Compare",{
      origin:other[0].timestamp_ms,units:[["RPM","rpm"]],samples:other,
    });
  };
  const regular=[sample(1000,0),sample(2000,4),sample(3000,5)];
  const tied=[sample(200,0),sample(200,4),sample(200,5)];
  const elapsed=compare(regular,regular);
  assert.equal(elapsed.byIndex,false);
  assert.ok(elapsed.time.low<0 && elapsed.time.high>3,"include the full earlier reference");
  for(const [samples,reference] of [[regular,tied],[tied,regular],[[],tied]]){
    const graph=compare(samples,reference);
    assert.equal(graph.byIndex,true);
    assert.ok(graph.time.high>5,"preserve original sample positions in decimated overviews");
    const ref=graph.bands[0].traces[0].reference;
    assert.ok(ref.includes(graph.position(4).toFixed(2)));
    if(samples.length)assert.equal(graph.bands[0].traces[0].path,ref);
  }
  const saved={0:{x:{},y:{},transform:"derivative"}};
  const switched=compare(regular,tied,saved);
  assert.equal(switched.bands[0].traces[0].path,compare(regular,tied).bands[0].traces[0].path,
    "a previous per-second transform cannot calculate a rate from sample numbers");
  assert.equal(saved[0].transform,"derivative","keep the original option for timed recordings");
});

test("visible time includes in-range readings from both matching CSV traces",()=>{
  const recording=start=>[0,start,start+1,12].map((t,i)=>({
    timestamp_ms:t*1000,values:{RPM:[0,1500,1800,3000][i]},
  }));
  const samples=recording(2);
  const row=series({...rows[0],units:"rpm"},0,{samples},"graph",false);
  const ranges={values:{0:{low:1000,high:2000}}};
  const options={0:{x:{visible:true},y:{}}};
  const fit=unit=>graphModel([row],samples,false,0,600,240,ranges,options,"Compare",{
    origin:0,units:[["RPM",unit]],samples:recording(8),
  }).time;
  const {low,high}=fit("rpm");
  assert.ok(low>0 && low<=2 && high>=9 && high<12,`Expected both 2–3 s and 8–9 s in ${low}–${high} s`);
  assert.ok(fit("Hz").high<4,"A mismatched reference must not extend the time axis");
});

test("opposite time directions reserve per-band scales and still point to the same readings",()=>{
  const samples=[0,1].map(i=>({timestamp_ms:i*1000,values:{RPM:900+i,ECT:15+i}}));
  const lines=rows.map((row,i)=>series(row,i,{samples},"graph",false));
  const mixed=graphModel(lines,samples,false,0,600,260,{}, {0:{x:{inverted:true},y:{}}});
  const [top,bottom]=mixed.bands;
  assert.ok(top.x[0]>top.x[1] && bottom.x[0]<bottom.x[1]);
  assert.ok(bottom.header-top.base>=18,"leave room for the reversed scale");
  assert.equal(mixed.separateTime,true);
  assert.equal(graphModel(lines,samples,false,0,600,260).separateTime,false);
});

test("value ticks fit the plot margin for compact padded limits and tightly zoomed readings",()=>{
  const samples=[18,87].map((RPM,i)=>({timestamp_ms:i*1000,values:{RPM}}));
  const lines=[series(rows[0],0,{samples},"graph",false)];
  const graph=graphModel(lines,samples,false,0,680,120);
  assert.equal(graph.left,54);
  assert.equal(graph.bands[0].ticks.length,2);
  assert.ok(graph.bands[0].ticks.every(t=>String(t.label).length<=7));
  const narrow=graphModel(lines,samples,false,0,680,120,{values:{0:{low:1.00000001,high:1.00000002}}});
  const {ticks}=narrow.bands[0];
  assert.equal(new Set(ticks.map(t=>t.label)).size,ticks.length);
  assert.ok(ticks.every(t=>String(t.label).length*6<narrow.left-5));
});

test("isolated reference samples have distinct markers without bridging gaps",()=>{
  const samples=[0,1,2].map(i=>({timestamp_ms:100*i,values:{RPM:i}}));
  const row=series({...rows[0],units:"rpm"},0,{samples},"graph",false);
  const reference={origin:0,units:[["RPM","rpm"]],samples:[samples[0],{...samples[1],values:{}},samples[2]]};
  const graph=graphModel([row],samples,false,0,600,240,{},{},"Compare",reference);
  const trace=graph.bands[0].traces[0];
  assert.doesNotMatch(trace.reference,/L/);
  assert.equal(trace.referencePoints.match(/M/g).length,2);
  assert.equal(trace.points,"");
});

test("a single reading and isolated samples have markers without connecting across gaps",()=>{
  const first=model([{timestamp_ms:120000,values:{RPM:800}}],false);
  assert.match(first.bands[0].traces[0].points,/^M/);
  assert.equal(first.bands[1].traces[0].points,"");
  const gaps=model([800,undefined,1200,1400].map((RPM,i)=>({timestamp_ms:120000+100*i,values:{RPM}})),false);
  const line=gaps.bands[0].traces[0];
  assert.equal(line.points.match(/M/g).length,1);
  assert.equal(line.path.match(/L/g).length,1);
});

test("a normalized constant has no threshold scale and switches stay stepped in instrument trends",()=>{
  const samples=[{timestamp_ms:0,values:{RPM:800,S1:0}},{timestamp_ms:100,values:{RPM:800,S1:1}}];
  const rpm=series(rows[0],0,{samples},"graph",false);
  const model=graphModel([rpm],samples,true,0,800,500,{},{},"Normalized");
  assert.ok(!Number.isFinite(model.bands[0].traces[0].mark(5000)));
  const trend=series({id:"S1",units:"On/Off",discrete:true,decimals:0},1,{samples},"dash",true);
  assert.match(trend.path,/H.*V/);
});

test("automatic groups use units and compatible fixed scales, normalized bands retain raw values",()=>{
  const samples=[{timestamp_ms:12300,values:{A:10,B:20,C:5500,S1:0}},{timestamp_ms:13300,values:{A:30,B:30,C:6000,S1:1}}];
  const lines=["A","B","C","S1"].map((id,i)=>series({id,units:i===3?"On/Off":"°C",discrete:i===3,min:0,max:i===2?8000:100},i,{samples},"graph",false));
  const grouped=graphModel(lines,samples,false,12300,800,500,{},{},"Grouped");
  assert.equal(grouped.bands.length,3);
  assert.deepEqual(grouped.bands[0].traces.map(t=>t.row.id),["A","B"]);
  assert.match(grouped.bands[2].traces[0].path,/H.*V/);
  const norm=graphModel(lines,samples,true,12300,800,500,{},{},"Normalized");
  assert.equal(norm.bands.length,1);
  assert.equal(norm.bands[0].traces[0].path,norm.bands[0].traces[2].path);
  assert.equal(norm.bands[0].traces[2].row.points[0],5500);
  assert.equal(series(lines[0],15,{samples},"graph",false).color,lines[0].color);
  const cmp=graphModel(lines,samples,false,12300,800,500,{},{},"Compare",{
    units:[["A","°C"],["B","°F"]],origin:81200,count:2,samples:[{timestamp_ms:81200,values:{A:50,B:68}},{timestamp_ms:82200,values:{A:80,B:72}}]});
  assert.ok(cmp.bands[0].traces[0].reference);
  assert.ok(!cmp.bands[1].traces[0].reference);
  assert.ok(cmp.bands[0].axis.high>80);
});

test("split strips share relative seconds and use the visible samples, independent of gauge limits",()=>{
  const samples = Array.from({length:200},(_,j)=>{
    const i=j+45, n=60-Math.abs(60-i%120);
    return {timestamp_ms:120000+i*100,values:{RPM:800+100*n,ECT:82+Math.floor(n/3)}};
  });
  const split=model(samples,false);
  assert.equal(split.bands.length,2);
  assert.equal(split.times[0],4.5);
  assert.equal(split.times.at(-1),24.4);
  const [rpm,ect]=split.bands;
  assert.ok(rpm.axis.low<800 && rpm.axis.high>6800);
  assert.ok(ect.axis.low>78 && ect.axis.high<106);
  assert.deepEqual(rpm.traces.map(t=>t.row.color),["#3da8dc"]);
  const {bands:[shared]}=model(samples,true);
  assert.equal(shared.traces.length,2);
  assert.ok(shared.axis.low<82 && shared.axis.high>6800);
  assert.ok(shared.axis.high<7500);
  assert.equal(shared.traces[1].row.color,ect.traces[0].row.color);
});

test("a combined chart puts identical numbers at identical heights and keeps gaps",()=>{
  const readings=[[-1,0],[20,20],[undefined,30],[20,40],[30,50]];
  const samples=readings.map(([RPM,ECT],i)=>({timestamp_ms:120000+[0,10,20,30,80][i],values:{RPM,ECT}}));
  const {bands:[band],x}=model(samples,true);
  const [rpm,ect]=band.traces;
  const point=trace=>trace.path.match(/L[\d.]+ [\d.]+/)[0];
  assert.equal(point(rpm),point(ect));
  assert.equal(rpm.path.match(/M/g).length,2);
  assert.ok(Math.abs((x[1]-x[0])/(x[4]-x[0])-0.125)<1e-6);
  assert.ok(band.axis.low<-1);
});

test("visible time follows manual values, linked strips use one scale",()=>{
  const samples=[10,500,510,1000].map((RPM,i)=>({timestamp_ms:i*1000,values:{RPM,ECT:20}}));
  const lines=rows.map((r,i)=>series(r,i,{samples},"graph",false));
  const opt={0:{x:{visible:true},y:{}}};
  const range={values:{0:{low:450,high:600}}};
  const fit=graphModel(lines,samples,false,0,640,480,range,opt);
  assert.ok(fit.time.low>0 && fit.time.high<3);
  const linked=graphModel(lines,samples,false,0,640,480,{}, {linkValues:true});
  assert.equal(linked.bands[0].axis.high,linked.bands[1].axis.high);
  assert.ok(linked.bands[1].axis.high>1000);
});

test("display math preserves gaps and raw CSV with repeated times and quoted names",()=>{
  const samples=[10,100,undefined,0,1,100].map((RPM,i)=>({timestamp_ms:1000+Math.max(i-1,0)*1000,values:{RPM}}));
  const row=series({...rows[0],name:'Speed, "engine"',units:"rpm"},0,{samples},"graph",false);
  const draw=style=>graphModel([row],samples,true,1000,640,400,{}, {0:{x:{},y:{},...style}}).bands[0];
  const log=draw({transform:"log10"});
  assert.ok(log.axis.high<3 && log.axis.low<0);
  assert.equal(log.traces[0].path.match(/M/g).length,2);
  assert.ok(draw({reduction:"mean",bucket:3}).axis.high<60);
  assert.ok(draw({reduction:"peak",bucket:3}).axis.high>100);
  assert.doesNotMatch(draw({transform:"derivative"}).traces[0].path,/NaN|Infinity/);
  assert.equal(graphCsv([row],samples),'time (s),"Speed, ""engine"" [RPM] (rpm)"\r\n1,10\r\n1,100\r\n2,\r\n3,0\r\n4,1\r\n5,100\r\n');
});

test("a constant channel has a meaningful scale independent of quality",()=>{
  const reading=(value,extra={})=>series({id:"X",decimals:0,gauge_range:[value,value],...extra},0,
    {connected:true,samples:[{timestamp_ms:1,values:{X:value}}]},"dash",true);
  assert.equal(reading(100).fraction,1);
  assert.equal(reading(100).scaleKind,"Constant");
  assert.equal(reading(-5).high,0);
  assert.equal(reading(0).fraction,0);
  assert.equal(reading(100,{min:0,max:200}).fraction,.5);
  assert.equal(reading(100,{min:0,max:200}).scaleKind,"Defined");
});

test("constant and absent series stay finite when timestamps coincide",()=>{
  const samples=Array.from({length:3},()=>({timestamp_ms:120000,values:{RPM:0}}));
  const {x,bands:[rpm,empty]}=model(samples,false,455,240);
  assert.ok(x[0]<x[1] && x[1]<x[2]);
  assert.equal(rpm.axis.low,-rpm.axis.high);
  assert.match(rpm.traces[0].path,/^M[\d.]+ [\d.]+L[\d.]+ [\d.]+$/);
  assert.equal(empty.traces[0].path,"");
  assert.equal(empty.traces[0].row.quality,"Missing");
});

test("sparse cursor keeps earlier readings and repeated timestamps without exposing hidden values",()=>{
  const view={
    count:6,connected:true,
    samples:[4,5].map(i=>({timestamp_ms:0,values:{RPM:800+i,ECT:99}})),
    entries:rows.map(row=>({id:row.id,graph:true})),
    rows:[rows[0],{...rows[1],trace:[[0,0,0],[2,0,2],[5,0,5]]}]
  };
  const timeline=graphSamples(view);
  assert.deepEqual(timeline.map(s=>s.values.ECT),[0,2,undefined,5]);
  assert.deepEqual(timeline.map(s=>s.values.RPM),[undefined,undefined,804,805]);
  const lines=view.rows.map((row,i)=>series(row,i,view,"graph",false));
  const {x,bands:[rpm,ect]}=graphModel(lines,timeline,false,0,640,480);
  assert.ok(rpm.traces[0].path.startsWith("M"+x[2].toFixed(2)));
  assert.ok(ect.traces[0].path.startsWith("M"+x[0].toFixed(2)));
  assert.doesNotMatch(ect.traces[0].path,/L/);
  assert.equal(ect.traces[0].points.match(/M/g).length,3);
  assert.equal(view.samples[1].values.ECT,99,"the display must not modify samples");
});

test("recent traces break on missing acquisitions before display math, regardless of elapsed time",()=>{
  const row={...rows[1],trace:[[0,0,10],[1,5000,15],[3,5010,25],[4,6010,28]]};
  const view={count:5,connected:true,samples:[],entries:[{id:"ECT",graph:true}],rows:[row]};
  const samples=graphSamples(view);
  const line=series(row,0,view,"graph",false);
  const plot=style=>graphModel([line],samples,false,0,640,480,{}, {0:{x:{},y:{},...style}}).bands[0].traces[0];
  assert.equal(plot({}).path.match(/[ML]/g).join(""),"MLML");
  for(const style of [{transform:"derivative"},{bucket:4,reduction:"mean"}]){
    const trace=plot(style);
    assert.doesNotMatch(trace.path,/L/);
    assert.equal(trace.points.match(/M/g).length,2);
  }
  assert.deepEqual(samples.map(s=>s.sequence),[0,1,3,4]);
  assert.deepEqual(line.points,[10,15,25,28]);
});

test("visible-only Y follows the time window and auto pan keeps the selected span",()=>{
  const samples=[900,100,150,200,999].map((RPM,i)=>({timestamp_ms:i*100,values:{RPM}}));
  const lines=[series(rows[0],0,{samples,connected:true},"graph",false)];
  const options={0:{x:{},y:{visible:true}}};
  const chart=()=>graphModel(lines,samples,true,0,640,480,{time:{low:.1,high:.3}},options).bands[0].axis;
  assert.ok(chart().low<100 && chart().high>200 && chart().high<250);
  options[0].y.span=60;
  assert.deepEqual([chart().low,chart().high],[120,180]);
});

test("zoom stays anchored, pan links the time axes and only the selected strip locks its value range",()=>{
  const samples=[0,1,2,3,4].map(i=>({timestamp_ms:120000+i*100,values:{RPM:800+250*i, ECT:82+i}}));
  const auto=model(samples,false), [rpm,ect]=auto.bands;
  const time=adjustAxis(auto.time,0,auto.time.fraction(.1),.5);
  const ranges={time,values:[adjustAxis(rpm.axis,.25)]};
  const zoom=model(samples,false,810,544,ranges);
  const close=(a,b)=>assert.ok(Math.abs(a-b)<1e-6,`${a} vs ${b}`);
  close(zoom.x[1],auto.x[1]);
  close(zoom.x[2]-zoom.x[1],2*(auto.x[2]-auto.x[1]));
  close(zoom.bands[0].y(800)-rpm.y(800),.25*(rpm.base-rpm.top));
  close(zoom.bands[1].y(82),ect.y(82));
  samples.push({timestamp_ms:120500,values:{RPM:4000,ECT:120}});
  const updated=model(samples,false,810,544,ranges);
  close(updated.x[1],auto.x[1]);
  close(updated.bands[0].y(800),zoom.bands[0].y(800));
  assert.ok(updated.bands[1].axis.high>120);
  const reset=model(samples,false);
  assert.ok(reset.time.high>.5 && reset.bands[0].axis.high>4000);
});
