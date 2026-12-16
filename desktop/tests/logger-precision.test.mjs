import {test} from "node:test";
import assert from "node:assert/strict";
import {series} from "../src/logger.ts";

test("the same voltage retains its precision across views, range changes and resets",()=>{
  for(const max of [1.3,1.308,1.508,1.3]){
    const samples=[1.3,max].map((P18,timestamp_ms)=>({values:{P18},timestamp_ms}));
    for(const field of ["livedata","dash","graph"]){
      const row={id:"P18",data_range:[1.3,max],gauge_range:[1.3,max]};
      const view={connected:true,samples};
      const voltage=series({...row,decimals:3},0,view,field,false);
      assert.equal(voltage.format(voltage.min),"1.300");
      assert.equal(voltage.format(voltage.max),max.toFixed(3));
      assert.equal(voltage.format(voltage.value),max.toFixed(3));
      const integer=series({...row,decimals:0},0,view,field,false);
      assert.equal(integer.format(integer.min),"1");
      assert.equal(integer.format(integer.value),max.toFixed(0));
    }
  }
});
