const labels = {
  browser: "Chromium · direkt ausgefüllt",
  typing: "Chromium · getippte Eingabe",
  stealth: "Chromium getarnt · getippte Eingabe",
  missing: "Ohne Token",
  control: "Gültiger Kontrollfall",
  action: "Andere Formularaktion",
  site: "Andere Einbindung",
  duplicate: "Erneute Verwendung",
  early: "Mindestalter unterschritten",
  rate_raise: "Rate · 40. Aufgabe",
  rate_limit: "Rate · 128. Aufgabe",
  tor: "Tor",
  datacenter: "Rechenzentrum",
  spamhaus_drop: "Spamhaus DROP",
};

const botLabels = {
  no_script: "Einfacher Bot ohne JavaScript",
  native: "Eigenes Programm ohne Browser",
  too_fast: "Eigenes Programm, sendet sofort",
  replay: "Eine Prüfung 20-mal verwendet",
  other_form: "Prüfung aus einem anderen Formular",
  other_site: "Prüfung von einer anderen Website",
  one_address: "Massenversand von einer Adresse",
  many_addresses: "Verteilt über 200 Adressen",
  tor: "Verteilt über Tor-Adressen",
  datacenter: "Verteilt über Rechenzentren",
  spamhaus_drop: "Verteilt über Spamhaus-DROP-Adressen",
  human_timing: "Bot mit Pausen wie ein Mensch",
  visitors_own_line: "Simulierte Besucher am eigenen Anschluss",
  visitors_shared_line: "Simulierte Besucher am Anschluss des Massenversenders",
};

const reasonLabels = {
  bad_signature: "ohne gültige Prüfung",
  too_early: "zu schnell",
  used: "schon verwendet",
  wrong_action: "falsches Formular",
  bad_secret: "falsche Website",
  rate_limited: "zu viele Anfragen",
};

function known(names, key) {
  if (!Object.hasOwn(names, key)) throw Error("Unknown entry: " + key);
  return names[key];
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
    if (accepted) work.push(cpuMs.toFixed(1).replace(".", ",") + " ms CPU je Anmeldung");
  }
  const refused = Object.entries(reasons).map(([code, count]) => `${count} × ${known(reasonLabels, code)}`);
  const details = [work.join(" · "), ...refused].filter(Boolean).join("<br>");
  return `<td>${result} · ${accepted}&nbsp;von&nbsp;${attempts}<br><span>${details}</span></td>`;
}

function botTable({standard, strict}) {
  if (standard.length !== strict.length) throw Error("Incomplete bot comparison");
  const rows = standard.map((item, index) => {
    if (strict[index].name !== item.name) throw Error("Mismatched bot classes");
    return `<tr><th scope="row">${known(botLabels, item.name)}</th>${botCell(item, 16)}${botCell(strict[index], 17)}</tr>`;
  }).join("\n");
  return `<h2>Bot-Klassen</h2>
<p>Vollständige Anmeldungen über HTTP beim eigenen Dienst auf diesem Rechner. Die Zahl nennt, wie viele Anmeldungen durchkamen.</p>
<table id="bots" aria-label="Bot-Klassen nach Profil">
<thead><tr><th>Bot-Klasse</th><th>Standard · 16 Bit</th><th>Strenger · ab 17 Bit</th></tr></thead>
<tbody>${rows}</tbody></table>
<h2>Browser und einzelne Regeln</h2>`;
}

function median(samples) {
  if (samples.length !== 3 || !samples.every(x => Number.isFinite(x) && x >= 0)) {
    throw Error("Expected three CPU or elapsed time samples");
  }
  return samples.toSorted((a, b) => a - b)[1];
}

function cell({outcome, bits, cpuMs, readyMs}) {
  const value = median(cpuMs);
  const cpu = value < 0.001 ? "unter 0,001" : value.toFixed(readyMs ? 0 : 3).replace(".", ",");
  const elapsed = readyMs ? " · bereit nach " + median(readyMs) + " ms" : "";
  let result;
  if (outcome === "accepted") result = bits > 17 ? "gebremst, durchgekommen" : "durchgekommen";
  else if (outcome === "raise") result = "gebremst";
  else if (outcome === "count") result = "nur gezählt";
  else result = `abgewehrt · <code>${outcome}</code>`;
  return `<td>${result}${bits ? " · " + bits + " Bit" : ""}<br><span>${cpu} ms CPU${elapsed}</span></td>`;
}

export function report({standard, strict, form, bots}) {
  if (standard.length !== strict.length) throw Error("Incomplete comparison");
  const order = Object.keys(labels);
  const cases = standard.map((item, index) => {
    if (!labels[item.name] || strict[index].name !== item.name) throw Error("Mismatched cases");
    return [item, strict[index]];
  }).sort(([a],[b]) => order.indexOf(a.name) - order.indexOf(b.name));
  function rows(browser) {
    return cases.map(([item, comparison]) => {
      if (["browser", "typing", "stealth"].includes(item.name) !== browser) return "";
      return `<tr><th scope="row">${labels[item.name]}</th>${cell(item)}${cell(comparison)}</tr>`;
    }).join("\n");
  }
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
  thead, .group { background:light-dark(#edf4ef,#19382e); color:var(--accent) }
  code { display:inline-block; font-size:.92em }
  span { display:inline-block; font-variant-numeric:tabular-nums; color:light-dark(#415d53,#b8d5c9); font-size:.92em }
  @media(max-width:42rem) {
    th:first-child { width:30% }
    th,td { padding:.4rem .23rem }
    th { hyphens:auto }
    body { font-size:.9rem; padding:1rem 2vw }
  }
</style>
<h1>Torwache · Lokaler Prüfbericht</h1>
${bots ? botTable(bots) : ""}
<p>Drei Durchläufe je Fall und Profil, jeweils der mittlere Messwert. Die Rate ist aktiv. Im strengeren Profil erhöhen Automatisierung und Listentreffer die Schwierigkeit.</p>
<table aria-label="Ergebnisse nach Profil">
<thead><tr><th>Prüffall</th><th>Standard · 16 Bit</th><th>Strenger · ab 17 Bit</th></tr></thead>
<tbody><tr class="group"><th colspan="3">Testseite · Browser-CPU bis zur Versandbereitschaft</th></tr>
${rows(true)}</tbody>
<tbody><tr class="group"><th colspan="3">Dienst · CPU je Entscheidung im lokalen Testprozess</th></tr>
${rows(false)}</tbody></table>
${form ? `<p>Die Testseite wies ${form.missing} Anmeldungen ohne Token mit HTTP 412 ab und bestätigte ${form.confirmed} Anmeldungen aus Chromium.</p>` : ""}
<p>„Gebremst“ bedeutet eine schwerere Aufgabe. Ein höherer Zeitwert ist dafür keine Voraussetzung.
Bei den einzelnen Regeln zu Rate und Listen wird nur die Ausgabe der Aufgabe geprüft. Alle Listeneinträge sind erfunden.</p>
<p>Echte Menschen wurden nicht gemessen. Besucher und ihre Adressen sind simuliert.</p>
</html>`;
}
