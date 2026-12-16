import {test} from "node:test";
import assert from "node:assert/strict";
import {palettes,heat,differenceScale,dockSizes} from "../src/theme.ts";

test("all heat and difference labels meet 4.5:1 including both saturated reds",()=>{
  const luminance=rgb=>rgb.map(n=>n/255).map(c=>c<=0.04045?c/12.92:((c+.055)/1.055)**2.4)
    .reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0);
  const deltas=[false,true].map(light=>differenceScale(light,1));
  for(let i=0;i<=255;i++){
    for(const style of [...Object.keys(palettes).map(name=>heat(i,0,255,name)),...deltas.map(d=>d.style(i/127.5-1))]){
      const fill=luminance(style.match(/rgb\(([^)]+)\)/)[1].split(" ").map(Number));
      const ink=luminance(style.split("#")[1].match(/../g).map(h=>parseInt(h,16)));
      assert.ok((Math.max(ink,fill)+.05)/(Math.min(ink,fill)+.05)>=4.5,style);
    }
  }
});

test("docks shrink continuously and return to their preferred dimensions",()=>{
  for(const scale of [1,1.25,1.5,1.75,2]){
    const sizes=(w,h=650)=>dockSizes(w,h,scale,360,300,true,true);
    const preferred=sizes(1700*scale);
    assert.deepEqual(preferred,[360*scale,300*scale]);
    const [tree,inspector]=sizes(1280*scale,560*scale);
    assert.ok(1280*scale-tree-inspector>=720*scale,"Allow room for a folded map with both docks");
    const [left,right]=sizes(1368*scale,750*scale);
    // Twenty 36px columns, the RPM labels and the movable window's margins.
    assert.ok(1368*scale-left-right>=812*scale);
    let previous=0;
    for(let i=560;i<1500;i++){
      const w=Math.round(i*scale),[left,right]=sizes(w);
      const center=w-left-right;
      assert.ok(center>=w*.43);
      if(previous)assert.ok(Math.abs(center-previous)<=4);
      previous=center;
    }
    assert.deepEqual(sizes(1700*scale),preferred);
    assert.deepEqual(sizes(900*scale),sizes(900*scale));
  }
});
