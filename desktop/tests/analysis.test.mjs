import assert from "node:assert/strict";
import { test } from "node:test";
import { studioCopy, studioPaste, diameter } from "../src/analysis.ts";

test("Studio rejects raw counts rather than treating them as calibrated values",()=>{
  assert.throws(()=>studioPaste([1,2],"[RawSelection1D]\n100\t200",2,[]),/Copy scaled values/);
  assert.deepEqual(studioPaste([1,2],"[Selection1D]\n0.1234\t0.125",2,[]).values,[.1234,.125]);
});

test("Map Studio and transfer paste use source axes when widths differ",()=>{
  const source=studioCopy(["1","2","3","4"],[10,20],[900,1800]);
  assert.deepEqual(studioPaste([0,0,0,0,0,0],source,3,[]).values,[1,2,0,3,4,0]);
  assert.deepEqual(studioPaste([0,0],source,1,[]).values,[1,3]);
});

test("changing diameter units preserves physical dimensions",()=>{
  assert.equal(diameter("3", "in", "mm"),"76.2");
  assert.equal(diameter("0.0762", "m", "in"),"3");
  assert.throws(()=>diameter("abc","in","cm"));
});

test("Map Studio copies formatted data, full axes and holes in either orientation",()=>{
  const labels=["1.0","2.0","3.0","4.0"], x=[100,200], y=[10,20];
  assert.equal(studioCopy(labels,x,y,[0,3]),"[Selection3D]\n1.0\tx\nx\t4.0");
  const full=studioCopy(labels,x,y);
  assert.equal(full,"[Table3D]\n\t100\t200\n10\t1.0\t2.0\n20\t3.0\t4.0");
  assert.deepEqual(studioPaste([0,0,0,0],full,2,[3]).values,[1,2,3,4]);
  const curve=["10","20","30","30","30"],axis=[0,10,20,20,20];
  assert.equal(studioCopy(curve,axis,[],[0,4]),"[Selection1D]\n10\tx\tx\tx\t30");
  assert.equal(studioCopy(curve,axis,[]),"[Table2D]\n0\t10\t20\t20\t20\n10\t20\t30\t30\t30");
  assert.equal(studioCopy(["1","2"],[25.00984,694.63984],[]),"[Table2D]\n25.009840000000001\t694.63984000000005\n1\t2");
});

test("Studio paste clips at the edge and uses the selection's upper-left corner",()=>{
  const source=Array(9).fill(0);
  assert.deepEqual(studioPaste(source,"[SelectionAxes]\t100\t200\r\n10\t1\t\r\n20\t2\t3",3,[4]),
    {values:[0,0,0,0,1,0,0,2,3], touched:[4,7,8],skipped:1,outside:0});
  assert.deepEqual(studioPaste(source,"[Selection3D]\n1\tx\n2\t3",3,[5,7]),
    {values:[0,0,0,0,1,0,0,2,3], touched:[4,7,8],skipped:1,outside:0});
  const clipped=studioPaste(source,"1\t2\n3\t4",3,[5]);
  assert.deepEqual(clipped.touched,[5,8]);
  assert.equal(clipped.outside,2);
  assert.deepEqual(studioPaste(source,"1\t2\n3\t4",3,[],5),clipped);
  assert.deepEqual(studioPaste(source,"[Table3D]10\t20\n30\t1\t2\t3",3,[],5).touched,[0,1,2]);
  assert.deepEqual(source,Array(9).fill(0));
});
