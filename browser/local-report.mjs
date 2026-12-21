const labels = {
  browser: "Chromium · direkt ausgefüllt",
  typing: "Chromium · getippte Eingabe",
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
  if (outcome === "accepted") result = bits === 19 ? "gebremst, durchgekommen" : "durchgekommen";
  else if (outcome === "raise") result = "gebremst";
  else if (outcome === "count") result = "nur gezählt";
  else result = `abgewehrt · <code>${outcome}</code>`;
  return `<td>${result}${bits ? " · " + bits + " Bit" : ""}<br><span>${cpu} ms CPU${elapsed}</span></td>`;
}

export function report({standard, strict, form}) {
  if (standard.length !== strict.length) throw Error("Incomplete comparison");
  const order = Object.keys(labels);
  const cases = standard.map((item, index) => {
    if (!labels[item.name] || strict[index].name !== item.name) throw Error("Mismatched cases");
    return [item, strict[index]];
  }).sort(([a],[b]) => order.indexOf(a.name) - order.indexOf(b.name));
  function rows(browser) {
    return cases.map(([item, comparison]) => {
      if (["browser", "typing"].includes(item.name) !== browser) return "";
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
<p>Drei Durchläufe je Fall und Profil, jeweils der mittlere Messwert. Die Rate ist aktiv. Im strengeren Profil erhöhen Automatisierung und Listentreffer die Schwierigkeit.</p>
<table aria-label="Ergebnisse nach Profil">
<thead><tr><th>Prüffall</th><th>Standard · 16 Bit</th><th>Strenger · ab 17 Bit</th></tr></thead>
<tbody><tr class="group"><th colspan="3">Testseite · Browser-CPU bis zur Versandbereitschaft</th></tr>
${rows(true)}</tbody>
<tbody><tr class="group"><th colspan="3">Dienst · CPU je Entscheidung im lokalen Testprozess</th></tr>
${rows(false)}</tbody></table>
${form ? `<p>Die Testseite wies ${form.missing} Anmeldungen ohne Token mit HTTP 412 ab und bestätigte ${form.confirmed} reguläre Anmeldungen.</p>` : ""}
<p>„Gebremst“ bedeutet eine schwerere Aufgabe. Ein höherer Zeitwert ist dafür keine Voraussetzung.
Bei Rate und Listen wird nur die Ausgabe der Aufgabe geprüft. Die synthetischen Listen bleiben lokal.</p>
<p>Stealth-Browser, eigenständige native Bots, Massenversand, verteilte Anmeldungen und Mischverkehr mit echten Menschen wurden nicht gemessen.</p>
</html>`;
}
