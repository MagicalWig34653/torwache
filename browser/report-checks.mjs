import {test} from "node:test";
import assert from "node:assert/strict";
import {report} from "./local-report.mjs";

const row = (name, values) => ({name, attempts:20, accepted:20, bits:[16,16], cpuMs:12.34, reasons:{}, ...values});
const chromium = (bits, cpuMs) => ({name:"browser", outcome:"accepted", bits, cpuMs, readyMs:[1573,1600,1575]});
const service = {name:"duplicate", outcome:"used", bits:0, cpuMs:[0.02,0.07,0.05]};
const refused = {accepted:0, bits:[null,null], cpuMs:0};
const results = (standard, strict = standard) => ({
  standard:[chromium(16, [300,1000,200]), service], strict:[chromium(19, [900,1100,700]), service],
  form:{missing:6, confirmed:18}, bots:{standard, strict},
});

test("bot classes state the outcome, the reason in words and the cost per signup", () => {
  const output = report(results([
    row("native"),
    row("one_address", {attempts:200, accepted:200, bits:[16,20]}),
    row("no_script", {...refused, reasons:{bad_signature:20}}),
    row("replay", {accepted:0, reasons:{used:20}}),
  ]));
  assert.match(output, /Eigenes Programm, rechnet und wartet.*durchgekommen · 20&nbsp;von&nbsp;20.*16 Bit · 12,3 ms CPU je Anmeldung/);
  assert.match(output, /Massenversand.*gebremst, durchgekommen · 200&nbsp;von&nbsp;200.*16 bis 20 Bit/);
  assert.match(output, /ohne JavaScript.*abgewehrt · 0&nbsp;von&nbsp;20.*20 × ohne gültige Prüfung/);
  assert.match(output, /wiederverwendet.*>abgewehrt · 0&nbsp;von&nbsp;20.*20 × schon verwendet/);
});

test("refused visitors are false positives, not a success", () => {
  const output = report(results([row("visitors_shared_line", {...refused, attempts:10, reasons:{used:10}})]));
  assert.match(output, /zu Unrecht abgewiesen · 0&nbsp;von&nbsp;10/);
  assert.doesNotMatch(output, /abgewehrt/);
});

test("browser rows show the median with its range, and the raised difficulty", () => {
  const output = report(results([row("native")]));
  assert.match(output, /Chromium.*durchgekommen · 16&nbsp;Bit.*300 ms CPU \(200 bis 1\.000\).*gebremst, durchgekommen · 19&nbsp;Bit.*900 ms CPU \(700 bis 1\.100\)/);
  assert.match(output, /bereit nach 1\.575 ms/);
});

test("the partly disguised browser is not presented as fully disguised", () => {
  const data = results([row("native")]);
  for (const profile of ["standard", "strict"]) data[profile].push({...data[profile][0], name:"stealth"});
  const output = report(data);
  assert.match(output, /Chromium ohne Fenster, teilweise getarnt/);
  assert.match(output, /nannte sich aber weiter „HeadlessChrome“/);
  assert.match(output, /auch den Namen ändert, wird nicht erkannt.*nicht gemessen/s);
});

test("every case appears once and no internal code is shown", () => {
  const output = report(results([row("replay", {accepted:0, reasons:{used:20}})]));
  assert.equal(output.match(/<th scope="row">/g).length, 2);
  assert.doesNotMatch(output, /<code>|HTTP \d|[a-z]+_[a-z]+/);
  assert.match(output, /höchstens 0,05 ms/);
});

test("an incomplete or unknown measurement is an error, not a gap", () => {
  const rows = [row("native")];
  assert.throws(() => report(results(rows, [])));
  assert.throws(() => report(results(rows, [row("replay")])));
  assert.throws(() => report(results([row("other")])));
  assert.throws(() => report(results([row("native", {reasons:{other:1}})])));
  const missing = results(rows);
  missing.strict = [{...chromium(19, []), readyMs:[]}, service];
  assert.throws(() => report(missing));
});
