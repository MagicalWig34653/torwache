import {test} from "node:test";
import assert from "node:assert/strict";
import {report} from "./local-report.mjs";

test("reports separate medians for both profiles and keeps rejections distinct from raised work", () => {
  const cases = [
    {name:"browser", outcome:"accepted", bits:16, cpuMs:[3,100,2]},
    {name:"duplicate", outcome:"used", cpuMs:[0.02,0.07,0.05]},
  ];
  const strict = [{...cases[0], bits:19, cpuMs:[9,11,7]}, cases[1]];
  const output = report({standard:cases, strict});
  assert.match(output, /Chromium.*durchgekommen.*3,000.*gebremst.*9,000/);
  assert.match(output, /abgewehrt.*used.*0,050/);
  assert.match(output, /nicht gemessen/);
  assert.throws(() => report({standard:cases, strict:strict.slice(1)}));
  assert.throws(() => report({standard:cases, strict:[{...strict[0],cpuMs:[]}, cases[1]]}));
});

test("tiny values are not rounded to zero and the rate thresholds are in order", () => {
  const cases = [
    {name:"rate_limit", outcome:"rate_limited", bits:0, cpuMs:[0,0.0002,0.0003]},
    {name:"rate_raise", outcome:"raise", bits:18, cpuMs:[0.02,0.07,0.05]},
  ];
  const output = report({standard:cases, strict:cases});
  assert.match(output, /unter 0,001 ms CPU/);
  assert.ok(output.indexOf("40. Aufgabe") < output.indexOf("128. Aufgabe"));
});
