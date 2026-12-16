import {test} from "node:test";
import assert from "node:assert/strict";
import {comparisonIssue,sameUnit} from "../src/chart.ts";

test("comparison units recognize compatible labels and keep physical dimensions distinct",()=>{
  assert.ok(sameUnit("kg/hr [Limit = 4096]","kg/h"));
  assert.ok(sameUnit("RPM"," rpm "));
  assert.ok(!sameUnit("kg/hr","g/s"));
  assert.ok(!sameUnit("mA","MA"));
  assert.ok(!sameUnit("Load [V]","Load [kg/hr]"));
  const units={unit:"kg/hr",x_unit:"V",y_unit:"rpm"};
  assert.equal(comparisonIssue(units,{...units,unit:"kg/h"}),"");
  assert.match(comparisonIssue(units,{...units,x_unit:"ms"}),/X.*V.*ms/);
  assert.match(comparisonIssue(units,{...units,y_unit:"s"}),/Y.*rpm.*s/);
  assert.match(comparisonIssue(units,{...units,unit:"g\/s"}),/Units differ.*kg\/hr.*g\/s/);
});
