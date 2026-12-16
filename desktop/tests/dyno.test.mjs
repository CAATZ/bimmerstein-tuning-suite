import { test } from "node:test";
import assert from "node:assert/strict";
import { differences, line, indexByRpm, rpmTicks } from "../src/dyno.ts";

test("RPM ticks retain narrow bounds, single overlaps and ordinary quarter steps",()=>{
  assert.deepEqual(rpmTicks(3000,3001),[3000,3000.25,3000.5,3000.75,3001]);
  assert.deepEqual(rpmTicks(3000,3000),[3000]);
  assert.deepEqual(rpmTicks(2000,6000),[2000,3000,4000,5000,6000]);
});

test("Dyno display interpolates only within shared RPM, with no extrapolation",()=>{
  const ref=[[1000,20,120],[2000,40,140],[3000,70,180]];
  const run=[[900,3,4],[1000,20,121],[1500,34,135],[3000,68,179],[4000,45,200]];
  assert.deepEqual(differences(run,ref),[[1000,0,1],[1500,4,5],[3000,-2,-1]]);
  assert.deepEqual(differences(run,ref.toReversed()),differences(run,ref));
  assert.equal(differences(run,[...ref,ref[1]]),undefined);
  assert.deepEqual(differences(run,[[6000,1,2],[7000,2,4]]),[]);
  assert.equal(indexByRpm(run,1480),2);
});
test("Large Dyno paths preserve extremes within each plotted column",()=>{
  const run=Array.from({length:200000},(_,i)=>[i,i===111222?900:5,i]);
  const text=line(run,1,x=>x,y=>y);
  assert.match(text,/111222\.0,900\.0/);
  assert.ok(text.length<49000);
});
