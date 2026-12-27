import { test } from "node:test";
import assert from "node:assert/strict";

// Only the label choice matters here. A fixed advance makes width checks deterministic.
globalThis.document={createElement:()=>({getContext:()=>({
  measureText(text){return {width:text.length*(this.font.startsWith("19px")?11.4:8)};}
})})};
const {measure,label,fitGrid,studioAxis,compactComparison}=await import("../src/workspace.ts");
delete globalThis.document;

test("Studio keeps distinct close breakpoints and signed changes visible",async()=>{
  const {differenceLabel}=await import("../src/numeric.ts");
  assert.deepEqual(studioAxis([0,.02,.1]),["0.00","0.02","0.10"]);
  assert.deepEqual(studioAxis([450,900,1100]),["450","900","1100"]);
  const labels=studioAxis([10000001,10000002,10000002]);
  assert.notEqual(labels[0],labels[1]);
  assert.equal(labels[1],labels[2]);
  assert.equal(differenceLabel(-.000001,2),"-0.000001");
  assert.equal(differenceLabel(0,2),"0.00");
});

const point=(real,text=real.toFixed(3),raw=Math.round(real*10))=>({real,text,raw});
const project=(x,cells=x,raw=false)=>measure({
  tables:[{kind:"2D"}],active:0,table:"Test",x,y:[point(0)],step:1,cells:[cells]
},raw,false,1,11);

test("headers keep signed fractional breakpoints, definition precision and adequate widths",()=>{
  const axis=[0,2.499,5.001,7.5,9.999].map(n=>point(n));
  const size=project(axis,axis.map(()=>point(1,"1")));
  assert.deepEqual(size.xLabels,["0.000","2.499","5.001","7.500","9.999"]);
  assert.deepEqual(size.yLabels,["0.000"]);
  assert.ok(size.columns.every(w=>w>=5*8+5));
  assert.equal(axis[1].text,"2.499");
  assert.deepEqual(project([0,0.0196,0.0392,0.0392].map(n=>point(n))).xLabels,["0.000","0.0196","0.0392","0.0392"]);
  assert.deepEqual(project([-2.5,-0.1,1.5,3.5].map(n=>point(n))).xLabels,["-2.500","-0.100","1.500","3.500"]);
  assert.deepEqual(project([point(.3,"0.30"),point(4.7,"4.70")]).xLabels,["0.30","4.70"]);
  assert.deepEqual(project([point(.3,"0",null),point(.4,"0",null)]).xLabels,["0.3","0.4"]);
  assert.deepEqual(project([point(-.000001,"-0"),point(.000001,"0")]).xLabels,["-0.000001","0.000001"]);
  assert.deepEqual(project([point(1/51,"0.020",null),point(2/51,"0.039",null)]).xLabels,["0.020","0.039"]);
  assert.deepEqual(project([point(3*.1,"0.30",null),point(4.7,"4.70",null)]).xLabels,["0.30","4.70"]);
  const close=[point(1.00000001,"1.00",null),point(1.00000002,"1.00",null)];
  assert.notEqual(project(close).xLabels[0],project(close).xLabels[1]);
});

test("display precision reveals a storage step with ties rounded to even",()=>{
  for(const [value,expected] of [[.125,"0.12"],[-.125,"-0.12"],[.375,"0.38"],[-.625,"-0.62"]]){
    const source=point(value,value.toFixed(1));
    assert.equal(label(source,false,.0625),expected);
    assert.equal(label(source,true,.0625),String(source.raw));
  }
  assert.equal(label(point(1.5,"2"),false,1),"1.5");
  assert.equal(label(point(2.5,"2"),false,1),"2.5");
  assert.notEqual(label(point(.1+.05,"0.2"),false,.1),label(point(.25,"0.2"),false,.1));
  assert.equal(label(point(-.001,"-0"),false,1),"-0.001");
  assert.equal(label(point(0,"-0"),false,1),"-0");
});
test("comparison text fits the existing column without clipping signs or inventing zero",()=>{
  assert.equal(compactComparison("+1.0017",7),"+1.0017");
  assert.equal(compactComparison("+1.0017",5),"+1.00");
  assert.equal(compactComparison("-117.91%",5),"-118%");
  assert.equal(compactComparison("+8.3333%",5),"+8.3%");
  assert.equal(compactComparison("45.00",3),"45");
  assert.equal(compactComparison("+100%",4),"+100");
  assert.equal(compactComparison("-0.000000013",5),"-1e-8");
  assert.equal(compactComparison("+0.0012",2),"+");
  assert.equal(compactComparison("From zero",4),"n/a");
  assert.equal(compactComparison("From zero",2),"∅");
  assert.equal(compactComparison("—",1),"—");
  assert.equal(compactComparison("0%",1),"0");
});

test("text, hex and raw headers keep their own scale",()=>{
  assert.deepEqual(project([point(0,"Off",null),point(1,"On",null)]).xLabels,["Off","On"]);
  assert.deepEqual(project([point(10,"0x0A"),point(11,"0x0B")]).xLabels,["0x0A","0x0B"]);
  const axis=[point(1.1),point(2.2)];
  assert.deepEqual(project(axis).xLabels,["1.100","2.200"]);
  assert.deepEqual(project(axis,axis,true).xLabels,["11","22"]);
  assert.deepEqual(project(axis).xLabels,["1.100","2.200"]);
});

test("legend uses display precision of the actual extrema, including raw on a descending scale",()=>{
  const axis=[point(1),point(2)];
  const row=[point(15.008,"15.0",45),point(549.999,"550.0",7)];
  const real=project(axis,row);
  assert.deepEqual([real.min,real.max,real.minLabel,real.maxLabel],[15.008,549.999,"15.0","550.0"]);
  const raw=project(axis,row,true);
  assert.deepEqual([raw.min,raw.max,raw.minLabel,raw.maxLabel],[7,45,"7","45"]);
});

test("the value font enlarges data rows while the axis keeps its own scale",()=>{
  const axis=[point(0),point(5)];
  const table={tables:[{kind:"3D"}],active:0,table:"Test",x:axis,y:[point(0)],cells:[[point(35,"35.0"),point(350,"350.0")]]};
  const large=measure(table,false,false,1,14);
  assert.deepEqual([large.head,large.row],[26,37]);
  assert.deepEqual(large.columns,[52,63]);
  assert.equal(large.head,measure(table,false,false,1,11).head);
});

test("Fit uses both available dimensions and always starts from the measured map",()=>{
  const axis=Array.from({length:16},(_,i)=>point(i/50,(i/50).toFixed(2)));
  const table={tables:[{kind:"3D"}],active:0,table:"MAF",x:axis,y:axis,
    cells:axis.map(()=>axis.map(()=>point(721.06,"721.06")))};
  const size=measure(table,false,false,1,11);
  const initial=fitGrid(size,866,472);
  assert.ok(initial.zoom<100 && initial.zoom>60);
  assert.ok(initial.columns.reduce((a,b)=>a+b,size.side)<=866);
  assert.ok(initial.row*16+size.head<=472);
  assert.ok(initial.columns.every(w=>w>=6*8*initial.zoom/100+7));
  const large=measure(table,false,false,1,14);
  const narrow=fitGrid(large,666,386);
  assert.ok(narrow.columns.reduce((a,b)=>a+b,large.side)<=666);
  assert.ok(narrow.font>=9 && narrow.row*16+large.head<=386);
  const precise=measure({...table,x:axis.map(v=>point(v.real))},false,false,1,14);
  const scroll=fitGrid(precise,666,386);
  assert.ok(scroll.limited && scroll.columns.every((w,i)=>w>=precise.headers[i]));
  const short=fitGrid(size,1500,294);
  assert.ok(short.zoom<100);
  assert.ok(short.row*16+size.head<=294);
  const wide=fitGrid(size,1500,850);
  assert.deepEqual([wide.zoom,wide.font,wide.row],[140,size.font*1.4,Math.round(size.row*1.4)]);
  assert.equal(wide.limited,false);
  // Six digits at 125% need 60 px per value plus padding and a border.
  const snug=size.side+16*(60+7)+1;
  assert.equal(fitGrid(size,snug,850).zoom,125);
  assert.ok(fitGrid(size,snug-1,850).zoom<125);
  const heightBound=fitGrid(size,1500,size.head+16*23+1);
  assert.equal(heightBound.row,23);
  assert.ok(heightBound.zoom>100 && heightBound.zoom<140);
  assert.deepEqual(fitGrid(size,866,472),initial);
  const manual=fitGrid(size,866,472,100);
  assert.deepEqual([manual.zoom,manual.font,manual.row],[100,size.font,size.row]);
  assert.ok(manual.columns.reduce((a,b)=>a+b,size.side)>866);
  assert.equal(fitGrid(size,1500,850,220).zoom,220);
});

test("Fit gives long curves one line at the zoom floor and budgets comparison characters",()=>{
  const axis=Array.from({length:256},(_,i)=>point(i));
  const size=measure({tables:[{kind:"2D"}],active:0,table:"MAF",x:axis,y:[point(0)],cells:[axis]},
    false,false,1,11);
  const fit=fitGrid(size,700,26+24);
  assert.equal(fit.zoom,60);
  assert.equal(size.head,26);
  assert.ok(fit.row>=fit.font*1.2+1 && fit.row<=23);
  assert.ok(fit.characters.every((n,i)=>n*8*.6+4<=fit.columns[i]));
  assert.ok(fit.characters.some(n=>n<9));
});
