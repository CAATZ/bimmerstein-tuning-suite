import {test} from "node:test";
import assert from "node:assert/strict";
import {arranged,layoutNames} from "../src/layout.ts";

test("one to twelve mixed windows stay inside the board after resize, split and return",()=>{
  for(const layout of layoutNames.filter(n=>!["Studio","Cascade","Focus"].includes(n))){
    for(let count=1;count<=12;count++){
      const panels=Array.from({length:count},(_,i)=>["grid","graph","compact"][i%3]);
      const get=(w,h,s=1,ratio={})=>arranged(layout,panels,w,h,s,ratio);
      const full=get(2000,800);
      for(const [width,height] of [[430,161],[919,426],[1024,652],[2900,1198]]){
        const custom=Object.fromEntries(get(width,height).dividers.map((d,i)=>[d.key,i%2?.1:.9]));
        const {rects,dividers}=get(width,height,1.25,custom);
        assert.equal(rects.length,count);
        for(const [i,r] of rects.entries()){
          const msg=layout+" "+count+" "+JSON.stringify(r);
          assert.ok(r.width>0 && r.height>0 && r.x>=0 && r.y>=0 && r.x+r.width<=width && r.y+r.height<=height,msg);
          for(const p of rects.slice(i+1)){
            assert.ok(r.x+r.width<=p.x || p.x+p.width<=r.x || r.y+r.height<=p.y || p.y+p.height<=r.y,msg);
          }
        }
        assert.ok(dividers.every(d=>d.x>=0 && d.y>=0));
      }
      assert.deepEqual(get(2000,800),full);
    }
  }
});
test("Automatic uses panel content and shape, with a shared divider for four panels",()=>{
  const auto=(k,w,h)=>arranged("Automatic",k,w,h,1,{});
  assert.ok(auto(["grid","compact"],1200,600).rects[0].width>650);
  assert.equal(auto(["grid","graph"],400,800).rects[1].x,0);
  const k=Array(4).fill("grid");
  const out=arranged("Four panels",k,1100,600,1,{"x2-1":.65});
  assert.equal(out.rects[0].width,out.rects[2].width);
  assert.ok(out.rects[0].width>660);
  assert.equal(out.dividers.length,2);
});
