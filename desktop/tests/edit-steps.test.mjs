import {test} from "node:test";
import assert from "node:assert/strict";
import {editSteps,stepKey,stepHint} from "../src/edit-steps.ts";

const table={unit:"deg",step:.75,fine_increment:.25,coarse_increment:3};
test("buttons and keyboard use the same requested amount in defined and raw units",()=>{
  for(const raw of [false,true]){
    const steps=editSteps(table,raw);
    const {fine,coarse}=steps;
    assert.deepEqual([fine,coarse],raw?[1,2]:[.25,3]);
    for(const [shift,n] of [[false,fine],[true,coarse]]){
      assert.equal(stepKey(steps,"PageUp",shift),n);
      assert.equal(stepKey(steps,"PageDown",shift),-n);
    }
    assert.equal(stepKey(steps,"+",false),coarse);
    assert.equal(stepKey(steps,"_",true),-coarse);
    for(const key of ["-","=","*","F2","0"])assert.equal(stepKey(steps,key,false),undefined);
  }
});
test("a requested step smaller than a stored count is identified, zero never edits",()=>{
  const steps=editSteps({...table,coarse_increment:0},false);
  const hint=stepHint(steps,"Fine",1);
  assert.match(hint,/0\.25 deg/);
  assert.match(hint,/0\.75 deg/);
  assert.match(hint,/Page Up/);
  assert.match(stepHint(steps,"Coarse",-1),/zero/i);
  assert.equal(stepKey(steps,"PageDown",true),undefined);
  assert.equal(stepKey(steps,"+",false),undefined);
  assert.doesNotMatch(stepHint(editSteps(table,true),"Fine",-1),/deg/);
});
