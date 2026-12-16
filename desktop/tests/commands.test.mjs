import { test } from "node:test";
import assert from "node:assert/strict";
import { commands, matches } from "../src/commands.ts";

test("Prioritize the exact action name over a related keyword or shortcut",()=>{
  const fn=()=>{};
  const items=commands({Edit:[
    {name:"Copy Selection",run:fn},
    {name:"Edit selection…",run:fn},
    {name:"Set revert point",run:fn},
    {name:"Revert table",run:fn,key:"Ctrl+Shift+Z"},
    {name:"Copy as",disabled:true,items:[{name:"Raw",run:fn}]}
  ]});
  assert.equal(matches(items,"edit selection")[0].name,"Edit · Edit selection…");
  assert.equal(matches(items,"Revert table")[0].name,"Edit · Revert table");
  assert.equal(matches(items,"Set table")[0].name,"Edit · Set revert point");
  assert.equal(matches(items,"Ctrl+Shift+Z")[0].name,"Edit · Revert table");
  assert.equal(matches(items,"raw copy")[0].disabled,true);
});
