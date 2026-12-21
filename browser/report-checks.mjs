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

test("bot classes state the outcome, the reason in words and the cost per signup", () => {
  const cases = [{name:"browser", outcome:"accepted", bits:16, cpuMs:[3,100,2]}];
  const row = (name, values) => ({name, attempts:20, accepted:20, bits:[16,16], cpuMs:12.34, reasons:{}, ...values});
  const bots = {
    standard: [
      row("native"),
      row("one_address", {attempts:200, accepted:127, bits:[16,18], reasons:{rate_limited:73}}),
      row("no_script", {accepted:0, bits:[null,null], cpuMs:0, reasons:{bad_signature:20}}),
    ],
    strict: [
      row("native", {bits:[17,17]}),
      row("one_address", {attempts:200, accepted:127, bits:[17,19], reasons:{rate_limited:73}}),
      row("no_script", {accepted:0, bits:[null,null], cpuMs:0, reasons:{bad_signature:20}}),
    ],
  };
  const output = report({standard:cases, strict:cases, bots});
  assert.match(output, /Eigenes Programm ohne Browser.*durchgekommen · 20&nbsp;von&nbsp;20.*16 Bit · 12,3 ms CPU je Anmeldung/);
  assert.match(output, /Massenversand.*gebremst, teils abgewehrt · 127&nbsp;von&nbsp;200.*16 bis 18 Bit.*73 × zu viele Anfragen/);
  assert.match(output, /ohne JavaScript.*abgewehrt · 0&nbsp;von&nbsp;20.*20 × ohne gültige Prüfung/);
  const visitors = [row("visitors_shared_line", {attempts:10, accepted:0, bits:[null,null], reasons:{rate_limited:10}})];
  const shared = report({standard:cases, strict:cases, bots:{standard:visitors, strict:visitors}});
  assert.match(shared, /zu Unrecht abgewiesen · 0&nbsp;von&nbsp;10/);
  assert.doesNotMatch(shared, /abgewehrt/);
  const unknown = {standard:[row("other")], strict:[row("other")]};
  assert.throws(() => report({standard:cases, strict:cases, bots:unknown}));
  assert.throws(() => report({standard:cases, strict:cases, bots:{...bots, strict:[]}}));
});
