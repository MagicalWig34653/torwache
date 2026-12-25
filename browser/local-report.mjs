const botLabels = {
  no_script: "Einfacher Bot ohne JavaScript",
  native: "Eigenes Programm, rechnet und wartet",
  too_fast: "Eigenes Programm, sendet sofort",
  replay: "Verbrauchte Prüfung wiederverwendet",
  other_form: "Prüfung aus einem anderen Formular",
  other_site: "Prüfung von einer anderen Website",
  one_address: "Massenversand von einer Adresse",
  many_addresses: "Verteilt über 200 Adressen",
  tor: "Verteilt über 40 Tor-Adressen",
  datacenter: "Verteilt über 40 Rechenzentrums-Adressen",
  spamhaus_drop: "Verteilt über 40 Adressen der Sperrliste Spamhaus DROP",
  tor_flood: "Flut über 200 Tor-Adressen",
  human_timing: "Bot mit Pausen wie ein Mensch",
  visitors_own_line: "Simulierte Besucher am eigenen Anschluss",
  visitors_shared_line: "Simulierte Besucher am Anschluss des Massenversenders",
};

const browserLabels = {
  browser: "Chromium ohne Fenster, direkt ausgefüllt",
  typing: "Chromium ohne Fenster, getippte Eingabe",
  stealth: "Chromium ohne Fenster, teilweise getarnt",
};

const reasonLabels = {
  bad_signature: "ohne gültige Prüfung",
  too_early: "zu schnell",
  used: "schon verwendet",
  wrong_action: "falsches Formular",
  bad_secret: "falsche Website",
};

const baseBits = {standard:18, strict:18};
const number = (value, digits = 0) =>
  value.toLocaleString("de-DE", {minimumFractionDigits:digits, maximumFractionDigits:digits, useGrouping:"always"});

function known(names, key) {
  if (!Object.hasOwn(names, key)) throw Error("Unknown entry: " + key);
  return names[key];
}

function sorted(samples) {
  if (samples.length !== 3 || !samples.every(x => Number.isFinite(x) && x >= 0)) {
    throw Error("Expected three CPU or elapsed time samples");
  }
  return samples.toSorted((a, b) => a - b);
}

function botCell({name, attempts, accepted, bits:[low, high], cpuMs, reasons}, base) {
  const slowed = high > base;
  let result = slowed ? "gebremst, durchgekommen" : "durchgekommen";
  if (!accepted) result = "abgewehrt";
  else if (accepted < attempts) result = slowed ? "gebremst, teils abgewehrt" : "teils abgewehrt";
  // a refused visitor is a false positive, not a success
  if (name.startsWith("visitors_")) result = accepted === attempts ? "angenommen" : "zu Unrecht abgewiesen";
  const work = [];
  if (high) {
    work.push((low === high ? low : `${low} bis ${high}`) + " Bit");
    if (accepted) work.push(number(cpuMs, 1) + " ms CPU je Anmeldung");
  }
  const refused = Object.entries(reasons).map(([code, count]) => `${count} × ${known(reasonLabels, code)}`);
  const details = [work.join(" · "), ...refused].filter(Boolean).join("<br>");
  return `<td>${result} · ${accepted}&nbsp;von&nbsp;${attempts}<br><span>${details}</span></td>`;
}

function browserCell({bits, cpuMs, readyMs}, base) {
  const [low, middle, high] = sorted(cpuMs);
  const result = bits > base ? "gebremst, durchgekommen" : "durchgekommen";
  return `<td>${result} · ${bits}&nbsp;Bit<br><span>${number(middle)} ms CPU (${number(low)} bis ${number(high)})`
    + `<br>bereit nach ${number(sorted(readyMs)[1])} ms</span></td>`;
}

// One row per case, both profiles side by side.
function rows(standard, strict, labels, cell) {
  if (standard.length !== strict.length) throw Error("Incomplete comparison");
  return standard.map((item, index) => {
    if (strict[index].name !== item.name) throw Error("Mismatched cases");
    return `<tr><th scope="row">${known(labels, item.name)}</th>${cell(item, baseBits.standard)}${cell(strict[index], baseBits.strict)}</tr>`;
  }).join("\n");
}

const table = (id, title, body) => `<table id="${id}" aria-label="${title} nach Profil">
<thead><tr><th scope="col">${title}</th><th scope="col">Standard · 18 Bit</th><th scope="col">Strenger · ab 18 Bit, mit Zuschlägen</th></tr></thead>
<tbody>${body}</tbody></table>`;

// The single decisions of the service stay in samples.json; the bot classes show their outcome.
export function report({standard, strict, form, bots}) {
  const isBrowser = item => Object.hasOwn(browserLabels, item.name);
  const decisions = [...standard, ...strict].filter(item => !isBrowser(item)).map(item => sorted(item.cpuMs)[1]);
  const slowest = Math.ceil(Math.max(...decisions) * 100) / 100;
  return `<!doctype html>
<html lang="de">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Torwache · Lokaler Prüfbericht</title>
<style>
  :root { color-scheme:light dark; --accent:light-dark(#11634e,#96e3bf); --line:light-dark(#c2d4cb,#415d53) }
  body { margin:auto; padding:2rem 4vw; max-width:68rem; background:light-dark(#fff,#11231e);
    color:light-dark(#192e28,#eff8f2); font:1rem/1.45 system-ui; overflow-wrap:anywhere }
  h1 { font-size:clamp(1.5rem,4vw,2rem); margin:0 }
  h2 { font-size:1.25rem; margin:1.8rem 0 0 }
  p { margin:.6rem 0 1.2rem }
  table { width:100%; table-layout:fixed; border-collapse:collapse; text-align:left }
  th:first-child { width:29% }
  th,td { padding:.48rem .6rem; border-bottom:1px solid var(--line); vertical-align:top }
  thead { background:light-dark(#edf4ef,#19382e); color:var(--accent) }
  span { display:inline-block; font-variant-numeric:tabular-nums; color:light-dark(#415d53,#b8d5c9); font-size:.92em }
  @media(max-width:42rem) {
    th:first-child { width:30% }
    th,td { padding:.4rem .23rem }
    th,td { hyphens:auto }
    body { font-size:.9rem; padding:1rem 2vw }
  }
</style>
<h1>Torwache · Lokaler Prüfbericht</h1>
<p>Geprüft wurde nur der eigene Dienst auf diesem Rechner. Je mehr Bit eine Aufgabe hat, desto länger wird gerechnet:
Jedes weitere Bit verdoppelt den Aufwand im Schnitt. „Gebremst“ heißt, dass die Aufgabe schwerer wurde.</p>
<h2>Bot-Klassen</h2>
<p>Die Zahl nennt, wie viele Anmeldungen durchkamen. Ab der 40. Anfrage einer Adresse in fünf Minuten wird die Aufgabe schwerer,
ab der 128. noch schwerer. Abgewiesen wird über die Menge niemand. Im strengeren Profil erschweren auch Listentreffer die Aufgabe, eine Flut aus einer Liste stärker.</p>
${table("bots", "Bot-Klasse", rows(bots.standard, bots.strict, botLabels, botCell))}
<h2>Browser auf der Testseite</h2>
<p>Mittlerer von drei Messwerten, in Klammern der kleinste und größte. Die Rechenzeit schwankt stark, weil jede Aufgabe
unterschiedlich viele Versuche braucht. Im strengeren Profil wird es für erkannte Automatisierung schwerer.</p>
${table("browsers", "Browser", rows(standard.filter(isBrowser), strict.filter(isBrowser), browserLabels, browserCell))}
<p><strong>Teilweise getarnt</strong> heißt: Der Browser verbarg das Merkmal für Automatisierung, nannte sich aber weiter „HeadlessChrome“.
Nur an diesem Namen wurde er erkannt. Wer auch den Namen ändert, wird nicht erkannt und deshalb auch im strengeren Profil nicht
gebremst. Dieser Fall ist hier nicht gemessen.</p>
<p>Die Testseite wies ${form.missing} Anmeldungen ohne Prüfung ab und bestätigte ${form.confirmed} Anmeldungen aus Chromium.
Der Dienst selbst brauchte je Entscheidung im mittleren Messwert höchstens ${number(slowest, 2)} ms CPU.</p>
<p>Echte Menschen wurden nicht gemessen. Besucher, ihre Adressen und alle Listeneinträge sind erfunden.</p>
</html>`;
}
