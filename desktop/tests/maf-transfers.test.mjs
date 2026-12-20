import assert from "node:assert/strict";
import { test } from "node:test";
import { mockIPC } from "@tauri-apps/api/mocks";
import { catalog, loadTransfers, mergeTransfers, transferCopy, transferPaste, transferVolts } from "../src/analysis.ts";

const flows = Array.from({length:256}, (_, i) => 1000+i);
const record = {id:"one", display_name:"Example", flow_values_kg_per_hr:flows};
const json = records => JSON.stringify({catalog_version:"v1", default_tube_diameters_in:{one:2.6}, records});

test("the 25 bundled transfers are independent defaults only for a missing catalog",async t=>{
  globalThis.window={};
  t.after(()=>{delete globalThis.window;});
  let saved=null;
  mockIPC(command=>{
    assert.equal(command,"maf_transfers");
    return saved;
  });
  const defaults=await loadTransfers();
  assert.equal(defaults?.length,25);
  assert.deepEqual(catalog(json(defaults)).records,defaults);
  defaults[0].flow_values_kg_per_hr[0]++;
  assert.notDeepEqual(await loadTransfers(),defaults);
  saved=[];
  assert.deepEqual(await loadTransfers(),[]);
  saved=[{...record,default_tube_diameter_in:2.6}];
  assert.deepEqual(await loadTransfers(),saved);
});

test("both forms of the Python v1 catalog retain identity, diameter and 256 values", () => {
  const custom = {...record, default_tube_diameter_in:3.25};
  assert.deepEqual(catalog(json([custom])).records,[custom]);
  assert.deepEqual(catalog(json([record])).records,[{...record,default_tube_diameter_in:2.6}]);
  assert.deepEqual(catalog(json([])).records,[]);
  assert.throws(()=>catalog('{"catalog_version":"v2","records":[]}'));
  assert.throws(()=>catalog('invalid'));
  assert.equal(catalog(json([{...record,flow_unit:"lb/hr"}])).records.length,0);
  assert.equal(catalog(json([{...record,flow_values_kg_per_hr:flows.slice(1)}])).records.length,0);
  const extra={...custom,id:"two"};
  const edited={...custom,display_name:"Edited"};
  assert.deepEqual(mergeTransfers([custom,extra],[edited]),[edited,extra]);
});

test("import review keeps the first valid record and reports skips separately from replacements",()=>{
  const existing={...record,default_tube_diameter_in:2.2};
  const item={...existing,id:"new"};
  const report=catalog(json([null,{...item,voltage_unit:"mV"},record,item,{...item,display_name:"duplicate"}]),[existing]);
  assert.deepEqual(report.records,[{...record,default_tube_diameter_in:2.6},item]);
  assert.equal(report.duplicates,1);
  assert.deepEqual(report.issues.map(issue=>issue.row),[1,2,5]);
  assert.deepEqual([...report.replacements],["one"]);
  assert.equal(existing.default_tube_diameter_in,2.2);
});

test("transfer clipboard keeps exact values across selection, full grid and JSON round trips",()=>{
  const data=Array(256).fill(0);
  data.splice(0,6,0.125,0.375,0.625,2.675,1.1250000000000002,0.9375);
  for(const selection of [[0,5],undefined]){
    const text=transferCopy(data,selection);
    assert.deepEqual(transferPaste(Array(256).fill(0),text,0,0),data);
  }
  assert.deepEqual(catalog(json([{...record,flow_values_kg_per_hr:data}])).records[0].flow_values_kg_per_hr,data);
});

test("manager clipboard drops axis headers on paste and preserves sparse cells", () => {
  const grid = new Array(256).fill(0);
  const rows = Array.from({length:16}, (_,i)=>[i,...flows.slice(i*16,i*16+16)].join("\t"));
  const clipboard = ["[Table3D]",flows.slice(0,16).join("\t"),...rows].join("\r\n");
  assert.deepEqual(transferPaste(grid,clipboard,18,36),flows);
  assert.deepEqual(transferPaste(grid,"[Table2D]\n0\t1\n"+flows.join("\t"),0,0),flows);
  assert.deepEqual(transferPaste(grid,"[Selection3D]\n3\tx\n4\t5",35,18).slice(18,36),[3,...new Array(15).fill(0),4,5]);
  assert.deepEqual(grid,new Array(256).fill(0));
  assert.equal(transferCopy(flows,[35,18]),"[Selection3D]\n1018.00\t1019.00\n1034.00\t1035.00");
  const full = transferCopy(flows);
  assert.equal(full.split("\n").length,18);
  assert.ok(full.startsWith("[Table3D]\n\t0\t0.02\t0.040000000000000001\t"));
  assert.deepEqual(transferPaste(grid,full,1,2),flows);
  assert.deepEqual([32,160,255].map(i=>transferVolts[i]),[0.63,3.13,4.98]);
});
