# Abweisungen nach Website, Formular und Schritt

Schnittstelle für Gastsysteme (Newsletter) und den eigenständigen Betrieb. In der Verwaltungsseite stehen dieselben Zahlen
auf der Seite eines Eingangswegs unter „Woher die Abweisungen kommen“ (Gastsysteme zeigen sie in ihrer eigenen Oberfläche).

## Was gezählt wird

Je Zeile: Einbindung (`integration`), Tag (`day`, Beginn in UTC, Millisekunden), `hostname`, `form`, `step`, `reason`, `count`.
Sonst nichts: keine IP-Adresse, keine Seitenadresse, keine E-Mail-Adresse.

| Feld | Bedeutung |
|---|---|
| `hostname` | Website aus `Origin` bzw. Token. `""`: keine Webseite nannte sich (kein Browser-Aufruf, lokale Datei). `"*"`: weitere |
| `form` | Kennung aus `data-form`. `""`: keine Kennung. `"*"`: weitere |
| `step` | `check`: Prüfung gestartet, noch nichts abgeschickt. `submit`: Formular abgeschickt, der Server hat nachgeprüft |
| `reason` | feste Kennung aus `verification::NAMES`; der deutsche Text steht in `names` der Antwort |

- `hostname` und `form` kommen von außen und sind fälschbar: **nur als Text ausgeben** (escapen, nie als Link).
- Behalten werden höchstens 100 Zeichen Hostname aus `a-z0-9.-_` und 40 Zeichen Kennung aus `A-Za-z0-9-_`. IP-Adressen und alles
  andere als Hostname zählen unter `"*"`, eine unpassende Kennung gilt als keine.
- Je Einbindung und Tag höchstens 50 Hostnamen und 20 Kennungen, der Rest unter `"*"`. Bei mehreren Instanzen auf einer Datenbank kann
  die Grenze um wenige Einträge überschritten werden.
- Aufbewahrung wie die Tageszahlen (396 Tage). Zahlen gibt es erst ab dem Update.
- „Letztes Mal“ ist nur auf den Tag bekannt; eine Uhrzeit wird nicht gespeichert.
- Die Summe aller Zeilen eines Tages entspricht `rejected` der Statistik (ab dem Update). Prüfungen, die zu keiner Einbindung
  gehören, stehen in keinem von beiden.
- Versucht das Widget es nach einem Fehlschlag selbst noch einmal, zählt das nicht als weitere Abweisung, sondern unter `retry`.
  Geht der erste Versuch schon unterwegs verloren und erst die Wiederholung wird abgewiesen, fehlt diese Abweisung in der
  Aufschlüsselung. Wer das Protokoll selbst spricht, kann `retry` setzen und so nur die Zählung umgehen, nie die Prüfung.

## Formular-Kennung

Am Container des Widgets, ohne Kennung bleibt alles wie bisher:

```html
<div class="cf-turnstile" data-sitekey="sk_…" data-form="footer"></div>
```

(oder `turnstile.render(el, { sitekey, form: "footer" })`). Die Kennung wird in Aufgabe und Token mitsigniert; die Prüfung gibt sie
zurück (`Confirmation::form`, bei `/v1/verify` das Feld `form`, nur wenn gesetzt).

## Gastsystem (Rust-Bibliothek)

1. Im eigenen `Store` drei Methoden ergänzen. Ohne sie baut und läuft alles wie bisher, nur ohne Aufschlüsselung:

   ```rust
   fn add_rejections(&self, rows: &[RejectedCount]) -> Result<(), String>;
   fn rejections(&self, from_ms: u64, to_ms: u64) -> Result<Vec<RejectedCount>, String>;
   fn forget_rejections(&self, before_ms: u64) -> Result<(), String>;
   ```

   Tabelle mit dem Schlüssel (`day`, `integration`, `hostname`, `form`, `step`, `reason`) und `count`; gleiche Schlüssel werden
   addiert. `step` speichert `RejectionStep::key()`, gelesen wird mit `RejectionStep::from_key`. `hostname`, `form` sind ASCII,
   höchstens 100 bzw. 40 Zeichen. `flush` und `prune`, die das Gastsystem schon aufruft, schreiben und löschen mit.

2. Beim Prüfen eines abgeschickten Formulars statt `verify`, damit auch Anfragen ohne Token (die meisten Bots) eine Website haben:

   ```rust
   let from = Submission { origin: origin_header, form: Some("footer") };
   guard.verify_from(secret, token, ACTION, from, now_ms)
   ```

   Was ein echtes Token sagt, geht vor.

3. Abfragen (Standard: die letzten 30 Tage):

   ```rust
   let query = RejectionQuery { integration: Some("c7-forms".into()), from: None, to: None };
   let found = guard.rejections(&query, now_ms)?;
   ```

`browser_challenge` und `browser_solve` lesen `form` und `retry` selbst. Wer `Request` oder `ChallengeSpec` selbst baut, ergänzt
`form` (und `retry`). Das ausgelieferte Widget ist `verification::WIDGET`, kommt also mit demselben Stand.

## Eigenständiger Dienst

`GET /admin/v1/rejections?integration=&from=&to=` und das MCP-Werkzeug `get_rejections` geben dasselbe:

```json
{"from": 1798070400000, "to": 1798150000000,
 "rows": [{"integration": "contact", "day": 1798070400000, "hostname": "copy.example.net", "form": "footer",
           "step": "check", "reason": "bad_origin", "count": 3}],
 "names": {"bad_origin": {"code": "bad_origin", "kind": "rejected", "text_de": "Ungültig: von einer nicht eingetragenen Website"}}}
```

Grenze des Dienstes: Die Vorabfrage (CORS-Preflight) einer nicht eingetragenen Website beantwortet er ohne Freigabe. Ein Browser
schickt die Prüfung dann gar nicht, sie zählt also nicht. Gezählt wird `bad_origin` dort nur von Aufrufen ohne diese Vorabfrage.
Wer die Vorabfrage für jede Website freigibt (wie das Newsletter-System), sieht auch die Website.
