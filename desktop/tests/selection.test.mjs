import {test} from "node:test";
import assert from "node:assert/strict";
import {selectionStats,selectionText} from "../src/selection.ts";

const value=n=>({real:n,text:n.toFixed(1),raw:n*10});
const view={x:[5,6,7].map(value),y:[10,20].map(value),cells:[[1,2,3],[4,5,6]].map(row=>row.map(value))};
const area={top:0,bottom:1,left:1,right:2};
const sparse={...area,cells:[2,4]};
test("selection summary respects holes and raw display",()=>{
  assert.deepEqual(selectionStats(view,area,false),{min:2,max:6,count:4,mean:4,sum:16});
  assert.deepEqual(selectionStats(view,sparse,true),{min:30,max:50,count:2,mean:40,sum:80});
});
test("plain, raw, labelled axes and transposed clipboard preserve sparse geometry",()=>{
  const copy=kind=>selectionText(view,sparse,kind,v=>v.text);
  assert.equal(copy("plain"),"\t3.0\n5.0\t");
  assert.equal(copy("axes"),"[SelectionAxes]\t6.0\t7.0\n10.0\t\t3.0\n20.0\t5.0\t");
  assert.equal(copy("transpose"),"\t5.0\n3.0\t");
  assert.equal(copy("raw"),"\t30\n50\t");
  assert.equal(copy("selection"),"[Selection3D]\nx\t3.0\n5.0\tx");
});
test("axis labels cannot be confused with data rows or columns",()=>{
  const labelled={...view,x:[value(5),{...value(6),text:"Load\tA"},value(7)],y:[{...value(10),text:"Row\r\nA"},value(20)]};
  assert.equal(selectionText(labelled,area,"axes",v=>v.text),"[SelectionAxes]\tLoad A\t7.0\nRow A\t2.0\t3.0\n20.0\t5.0\t6.0");
});
test("clipboard carries the source scale and calibrated precision even if the grid rounds it",()=>{
  const v={x:[{real:.3,text:"0",raw:null},{real:4.7,text:"5",raw:null}],y:[value(1)],
    cells:[[{real:.125,text:"0.12",raw:2},{real:1.5,text:"2",raw:24}]]};
  const pair={left:0,top:0,right:1,bottom:0};
  const copy=(kind,raw=false)=>selectionText(v,pair,kind,c=>c.text,raw);
  assert.equal(copy("selection"),"[Selection1D]\n0.125\t1.5");
  assert.equal(copy("selection",true),"[RawSelection1D]\n2\t24");
  assert.equal(copy("axes",true),"[SelectionAxes]\t0.3\t4.7\n1.0\t0.125\t1.5");
  assert.equal(copy("plain"),"0.12\t2");
  assert.equal(copy("raw"),"2\t24");
  assert.equal(selectionText(view,sparse,"selection",v=>v.text,true),"[RawSelection3D]\nx\t30\n50\tx");
});
