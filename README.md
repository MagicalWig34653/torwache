# torwache

Selbst betriebener Ersatz für Cloudflare Turnstile: ein kleiner Dienst in Rust mit Rechenaufgabe, einmaligen Tokens und
einem Widget ohne Framework.

**Stand: im Bau.** Fertig sind die Prüfbibliothek `crates/verification`, der Dienst `crates/service` mit eigener Datenbank,
Verwaltungs-API, MCP und Statistik, die [Verwaltungsseite](#verwaltungsseite), das Widget sowie [Image und Stack für Compose und Swarm](docs/deployment.md).
Der erste Einbau in ein Gastsystem (Newsletter) ist gemergt. Testen: `cargo test --workspace`.

## Dienst

```sh
(cd frontend && npm ci && npm run build) # Verwaltungsseite, wird ins Programm eingebettet
cargo build --release -p service         # ergibt target/release/torwache
torwache                                 # starten
```

Einbindungen, Vorgaben und Zahlen liegen in einer eigenen Datenbank (SQLite, eine Datei, eine Instanz). Verwaltet wird
über die [Verwaltungs-API oder MCP](#verwaltung). Eine neue Datenbank übernimmt einmal die Konfigurationsdatei
([example/torwache.toml](example/torwache.toml)); danach wird die Datei nicht mehr gelesen; liegt sie noch da, warnt der Dienst bei jedem Start. `SIGTERM` beendet sauber.

| Umgebung | Standard | Inhalt |
|---|---|---|
| `TORWACHE_DB_FILE` | `/var/lib/torwache/torwache.db` | Datenbank, auf ein Volume |
| `TORWACHE_CONFIG` | `/etc/torwache/torwache.toml` | einmalige Übernahme in eine neue Datenbank; darf fehlen |
| `TORWACHE_KEY_FILE` | `/run/secrets/torwache_key` | Signaturschlüssel, mindestens 32 Bytes |
| `TORWACHE_ADDRESS` | `0.0.0.0:8080` | API, hinter einen Reverse Proxy mit TLS |
| `TORWACHE_ADMIN_ADDRESS` | `127.0.0.1:8081` | Verwaltungs-API und MCP, nicht öffentlich machen |
| `TORWACHE_ADMIN_TOKEN_FILE` | `/run/secrets/admin_token` | Token der Verwaltung, mindestens 32 Zeichen; ohne Datei ist sie aus |
| `TORWACHE_ADMIN_ORIGIN` | leer | Adresse der Verwaltungsseite, z. B. `https://torwache.example.org`; schaltet die Anmeldung per Passkey ein (`http` nur für `localhost`) |
| `TORWACHE_PUBLIC_URL` | leer | öffentliche Adresse des Dienstes für die Einbau-Anleitung, z. B. `https://check.example.org` |
| `TORWACHE_PROXIES` | leer | Netze, deren `X-Forwarded-For` gilt, mit Komma getrennt |
| `TORWACHE_PUBLIC_HOST` | leer | Servername, auf den der CNAME einer externen Domain zeigt |
| `TORWACHE_PUBLIC_IPS` | leer | öffentliche IPv4/IPv6-Adressen des Servers für A/AAAA, mit Komma getrennt |
| `TORWACHE_DNS_SERVER` | System | Name-Server der DNS-Prüfung (`Adresse` oder `Adresse:Port`) |
| `TORWACHE_LIST_DIR` | `/var/lib/torwache/lists` | geladene IP-Listen, auf ein Volume |
| `TORWACHE_LIST_TOR` | Tor Project | Adressen der Liste, mit Komma getrennt, oder `off` |
| `TORWACHE_LIST_SPAMHAUS_DROP` | Spamhaus DROP und DROPv6 | ebenso |
| `TORWACHE_LIST_DATACENTER` | X4BNet `output/datacenter` | ebenso |

| Aufruf | Anfrage (JSON) | Antwort |
|---|---|---|
| `POST /v1/challenge` (Browser) | `sitekey`, `action`, `automation` | `challenge`, `bits`, `min_age_ms` |
| `POST /v1/solve` (Browser) | `challenge`, `nonce` | `token` |
| `POST /v1/verify` (Server) | `secret`, `token`, `action` | `success`, `hostname`, `action`, `issued_at` oder `reason` |
| `GET /healthz` | | je Einbindung `ok`, `weakened` (Mindestalter oder Rate aus), `restricted` (früher gespeicherter falscher Host oder Sitekey; Klartext im Feld `problem` der Übersicht), `off` oder `secret_missing`; unter `ip_lists` je Liste Stand, Alter, Einträge |

## Eingebettet in ein Gastsystem

Das Crate `verification` enthält den ganzen Ablauf; das Gastsystem bringt Einstellungen, Uhr und einen `Store` mit und
ruft `Guard` direkt auf, ohne Netzwerk. `secret_file` entfällt dort, das Gastsystem gibt das Secret je Einbindung an.

```rust
let integrations = settings::resolve_all(&serde_json::from_value(config)?, &[])?;
let settings = Settings::new(integrations, |name, _| Ok(secret_of(name)))?;
let guard = Guard::new(key, settings, &[], Box::new(store));
// Routen des Widgets: Körper rein, Status, JSON und Retry-After raus, wie beim Dienst
let answer = guard.browser_challenge(&body, origin, ip, now_ms);  // POST …/v1/challenge
let answer = guard.browser_solve(&body, ip, now_ms);              // POST …/v1/solve
let passed = guard.verify(secret, token, "signup", now_ms)?;     // beim Absenden
let numbers = guard.statistics(&StatisticsQuery::default(), now_ms)?;
guard.flush()?; guard.prune(now_ms)?;                            // regelmäßig
```

Der `Store` verbraucht Tokens genau einmal (`consume`) und hält die Zahlen (`add`, `counts`, `forget_counts`): je Zeile
Einbindung, Name, `hour` oder `day`, Beginn und Anzahl; gleiche Zeilen addieren sich. Was je Stunde und Tag gezählt,
summiert und wie lange behalten wird, entscheidet der Kern. `statistics` liefert je Einbindung `passed` (angenommen,
ausgeschaltete Wege eingeschlossen), `rejected` (abgewiesen mit jedem Grund, auch ohne Token und schon beim Lösen), `totals` und `series`.

## Verwaltung

**Externe Domains:** `PUT /admin/v1/domains/<domain>` (MCP `add_domain`) nennt die nötigen DNS-Einträge,
`POST /admin/v1/domains/<domain>/check` (`check_domain`) prüft CNAME-Kette, A und AAAA und sagt in Klartext, ob die
Domain aktiv ist; `GET /admin/v1/domains` (`list_domains`), `DELETE` (`remove_domain`) und
`GET /admin/v1/integrations/<name>/embed?domain=…` (`get_embed_code`). Ohne `domain` verwendet der Dienst die
einzige aktive Domain oder, wenn keine aktiv ist, die erreichbare `TORWACHE_PUBLIC_URL`. Bei mehreren aktiven
Domains muss die gewünschte angegeben werden. Sind weder eine eigene Domain noch eine öffentliche Adresse
eingetragen, enthält der Code eine Platzhalteradresse. Die Einbau-Anleitung in der Verwaltung verwendet dieselbe
Auswahl und zeigt denselben Code. Das Beispiel enthält `data-action="default"`, die voreingestellte Aktion des Widgets.
Übernimm beim Ersetzen eines bestehenden Einbaus die Aktion, die der Formularserver erwartet, etwa `data-action="contact"`.
Bei einer anderen Aktion kann der Formularserver gültige Einsendungen abweisen.
Schritte für DNS, Zoraxy und TLS:
[docs/deployment.md](docs/deployment.md#eigene-domain-extern-erreichbar).

### Verwaltungsseite

Mit `TORWACHE_ADMIN_ORIGIN` liefert die Verwaltungsadresse eine Oberfläche für Menschen: Eingangswege anlegen und
ändern (Vorschau vor dem Speichern), geheime Schlüssel einmal zeigen und erneuern, Statistik mit Verlauf,
Standardwerte, IP-Listen, Domains und Zugänge. Anmeldung per Passkey, wahlweise zusätzlich Benutzername und Passwort
(unter „Zugänge“ einschalten). Den ersten Einrichtungslink schreibt der Dienst beim Start ins Log. Betrieb hinter
einem Proxy: [docs/deployment.md](docs/deployment.md#verwaltungsseite-öffnen).

### API und MCP

Auf `TORWACHE_ADMIN_ADDRESS`, jede Anfrage mit `Authorization: Bearer <Admin-Token oder Assistenten-Schlüssel>` oder
(nur API, nicht MCP) mit der Sitzung einer Anmeldung, siehe unten. Einbindungen, Vorgaben, Statistik und Verlauf gibt es in API und MCP
gleich; die Verwaltungsseite nutzt dieselbe API. Zugänge gibt es nicht per MCP (siehe unten). Die früheren Werkzeugnamen `set_integration`, `remove_integration`, `set_defaults` und `get_statistics` funktionieren weiter, stehen aber nicht in der Werkzeugliste.

| API | MCP-Werkzeug (`POST /mcp`) | Wirkung |
|---|---|---|
| `GET /admin/v1/integrations` | `list_integrations` | alle Einbindungen mit jedem geltenden Wert und seiner Herkunft, Vorgaben, IP-Listen; unter `removed` die in den letzten 13 Monaten gelöschten |
| `GET /admin/v1/integrations/{name}` | `get_integration` | eine Einbindung |
| `PATCH /admin/v1/integrations/{name}` | `create_integration`, `update_integration` | anlegen oder ändern, wirkt sofort für neue Besucher |
| `DELETE /admin/v1/integrations/{name}` | `delete_integration` | löschen; Zahlen und Verlauf bleiben 13 Monate sichtbar |
| `POST /admin/v1/integrations/{name}/secret` | `rotate_integration_secret` | neuen geheimen Schlüssel, nur in dieser Antwort |
| `GET /admin/v1/defaults` | `get_defaults` | Werte für alle, die selbst nichts sagen, und jede Einbindung mit dem Wert, der für sie gilt |
| `PATCH /admin/v1/defaults` | `update_defaults` | diese Werte ändern; `?dry_run=true` zeigt vorher die wirksamen `values` und die Eingangswege |
| `GET /admin/v1/ip-lists` | `get_ip_lists` | geladene IP-Listen: Zustand, Alter in Stunden, Einträge |
| `POST /admin/v1/ip-lists/refresh` | `refresh_ip_lists` | jede geladene Liste sofort holen (Sekunden später sichtbar); die Quellen legt der Betrieb fest |
| `GET /admin/v1/stats` | `get_stats` | Zahlen je Einbindung; `integration`, `from`, `to` (Millisekunden), `resolution=hour\|day`; `names` gibt zu jedem Namen Art und deutschen Text |
| `GET /admin/v1/rejections` | `get_rejections` | Abweisungen je Tag, Website, Formular, Schritt und Grund; `integration`, `from`, `to`; siehe [docs/rejections.md](docs/rejections.md) |
| `GET /admin/v1/changes` | `list_changes` | Änderungsverlauf, neueste zuerst: wer, wann, auf welchem Weg (`api`, `mcp`, `import`), je Feld von → nach; `integration` nach Name filtern (leer für Standardwerte), danach `limit` (1 bis 500) |

Zugänge (nur API mit Sitzung einer angemeldeten Person; **kein MCP-Werkzeug**, und das Admin-Token bekommt hier 403,
damit sich ein Assistent weder selbst noch anderen Zugang gibt):

| API | Wirkung |
|---|---|
| `POST /admin/v1/setup-links` | Link zum Einrichten (`name`: Einladung für eine neue Person, sonst ein weiterer eigener Passkey); 15 Minuten, einmal |
| `GET /admin/v1/people`, `DELETE /admin/v1/people/{id}` | Personen; die letzte bleibt, Entfernen beendet ihre Sitzungen |
| `DELETE /admin/v1/passkeys/{id}` | eigenen Passkey entfernen; der letzte bleibt |
| `PUT /admin/v1/password`, `PUT /admin/v1/settings/password-login` | eigenes Passwort; Anmeldung mit Passwort ein oder aus (Standard: aus) |
| `GET`, `POST /admin/v1/agent-keys`, `DELETE …/{id}` | Schlüssel für Assistenten („Nur lesen“ oder „Lesen und ändern“), nur beim Anlegen sichtbar |
| `GET /admin/v1/access/changes` | Verlauf der Zugänge (`limit`) |

`PATCH` nimmt nur die zu ändernden Felder (JSON Merge Patch): `hosts`, `secret_file`, `sitekey`, `active`, `done_message`, `min_age`,
`pow`, `rate`, `automation`, `ip_lists`, `exempt_ips`, wie in der Beispieldatei. `null` nimmt einen Wert zurück, dann
gilt wieder der geerbte. `?dry_run=true` zeigt das Ergebnis, ohne zu speichern; jeder andere Parameter und jeder Parameter bei `DELETE` ergibt 400 und ändert nichts. Ist etwas falsch, ändert sich nichts und
`error` nennt den Grund. Eine neue Einbindung braucht `hosts`; `hosts` sind nur Namen wie `www.example.org` (ohne `https://`, Port, Pfad und Platzhalter, Großbuchstaben werden klein gelesen), ein `sitekey` hat nur Buchstaben, Ziffern, `_` und `-`; sonst lehnt der Dienst mit 400 ab und speichert nichts (ein früher gespeicherter falscher Wert verhindert den Start nicht, er steht als `warning:` im Log, bis er geändert ist); ohne `sitekey` bekommt sie einen aus ihrem Namen (`sk_<name>_<8 Zeichen>`); die Vorschau zeigt schon denselben.

```sh
curl -X PATCH http://127.0.0.1:8081/admin/v1/integrations/newsletter \
  -H "Authorization: Bearer $(cat admin_token)" \
  -d '{"hosts": ["www.example.org"], "secret_file": "/run/secrets/newsletter_secret"}'
```

**Anmeldung per Passkey (für die Oberfläche):** Mit `TORWACHE_ADMIN_ORIGIN` gibt es zusätzlich Sitzungen. Solange
niemand einen Passkey hat, schreibt der Dienst bei jedem Start einen Einrichtungslink ins Log (`First setup link …`);
wer ihn öffnet, richtet in 15 Minuten einmal einen Passkey ein und ist danach angemeldet. Weitere Geräte und Personen
richtet eine angemeldete Person mit einem weiteren Link ein. Das Admin-Token gibt keinen Zugang: Es erreicht diese
Wege nicht (403), und MCP kennt sie nicht. Der letzte Passkey lässt sich nicht entfernen. **Passkey verloren?** Wer auf der Maschine des Dienstes einen Befehl
ausführen kann, macht einen neuen Link (gültig 15 Minuten, einmal; die Befehle stehen auch in
[docs/deployment.md](docs/deployment.md#passkey-verloren)):

```sh
# Swarm (torwache ist der Stack-Name, bei älteren Stacks meist guard)
docker exec "$(docker ps -q --filter label=com.docker.swarm.service.name=torwache_torwache)" torwache recovery-link
# Compose, im Betriebsordner
docker compose -f stack.yml exec torwache torwache recovery-link
```

Danach das neue
Gerät einrichten, dabei den bisherigen Namen eingeben (dann kommt der Passkey zum eigenen Zugang), und den verlorenen Passkey entfernen. Token, API und MCP erreichen diesen Weg nicht. Jeder Link, jeder neue und
jeder entfernte Passkey steht im Verlauf der Zugänge. Eine Sitzung ist ein Cookie (`HttpOnly`, `SameSite=Strict`, bei `https` auch `Secure`),
sie endet nach 8 Stunden ohne Nutzung, spätestens nach 7 Tagen, und wird beim Abmelden oder beim Entfernen des Passkeys
sofort beendet. Eine Sitzung darf nur schreiben, wenn die Anfrage von der Verwaltungsseite kommt (`Origin`); MCP
nimmt nur das Token. Die Schritte der Anmeldung (ohne Sitzung erreichbar): `POST /admin/v1/auth/register/options` und
`…/register` (Link-Code), `POST /admin/v1/auth/login/options` und `…/login`; dazu `GET /admin/v1/auth/session` und
`POST /admin/v1/auth/logout`. Optionen und Antworten haben die JSON-Form von `PublicKeyCredential`
(`parseCreationOptionsFromJSON`, `toJSON`); verlangt sind ES256 und Nutzerprüfung am Gerät.

**Geheime Schlüssel:** Legt der Dienst eine Einbindung ohne `secret_file` an, erzeugt er den Schlüssel, zeigt ihn
einmal und speichert ihn verschlüsselt (AES-256-GCM, Schlüssel abgeleitet aus dem Signaturschlüssel). Mit
`secret_file` bleibt er wie bisher eine Datei, die beim Start und bei jeder Änderung gelesen wird. Ein neuer
Signaturschlüssel macht gespeicherte Schlüssel unlesbar (`secret_missing`, dann erneuern).

**Zahlen:** je Einbindung Summen und Verlauf, nach Stunden 14 Tage, nach Tagen 13 Monate, ohne IP-Adressen:
`challenge` (ausgegeben), `solved` (gelöst), `verification` (Prüfungen), `ok` (angenommen), `unchecked` (ausgeschaltet, ungeprüft), Ablehnungen nach
Grund (`used`, `expired`, `too_early`, `bad_secret`, `bad_origin` …) und Erschwernisse je Mechanismus
(`rate_raised`, `rate_slowed`, `automation_raised`, `tor_raised` …). Geschrieben wird alle zehn Sekunden und beim Beenden.

**Ungewöhnlich viel Betrieb:** Hat eine Einbindung in dieser oder der letzten Stunde mindestens 100 Aufgaben und mindestens
dreimal so viele wie in ihrer üblichen Spitzenstunde, oder in den letzten 24 Stunden mindestens 300 und mindestens dreimal
so viele wie an einem üblichen Tag, nennt die Statistik das unter `surge` (Beginn und Breite des Zeitraums in Stunden,
Aufgaben, üblicher Wert) und das Log einmal je Zeitraum. Es wird nichts erschwert. So fällt Versand über viele Adressen auf,
den die Rate je Adresse nicht sieht. Nicht erkannt wird, was zusammen mit den echten Besuchern unter dem Dreifachen des
Üblichen bleibt, oder unter 100 je Stunde und zugleich unter 300 in 24 Stunden.

## Widget und Wechsel von Turnstile

Für eine bestehende Seite wie [das Kontaktformular](browser/contact.html) ändern sich im Browser nur die
Skriptadresse und der öffentliche Schlüssel. Die Seite muss wie bisher auf den Callback warten, bevor sie sendet.
Für einen neuen Einbau dieses Element ins Formular setzen und die Funktionen der Seite als Callbacks angeben:

```html
<div class="cf-turnstile" data-sitekey="sk_contact_0001" data-action="contact"
     data-callback="ready" data-expired-callback="expired"></div>
<script src="https://guard.example.org/turnstile/v0/api.js" async defer></script>
```

- Der Dienst liefert das Skript mit `Cache-Control: public, max-age=3600` und einem `ETag` aus dem Inhalt (eine
  unveränderte Datei ergibt `304`). Ein neuer Stand des Widgets erreicht Besucher also spätestens nach einer Stunde.
  Alle anderen Wege des Dienstes sind `no-store`.
- **Empfohlen wie auf der [Beispielseite](browser/contact.html)** ist der automatische Start beim Öffnen
  des Formulars. Der Web Worker beginnt vor der ersten Eingabe. Kurze Prüfungen bleiben unsichtbar.
  `ready(token)` schaltet den Versand frei, `expired()` sperrt ihn nach vier Minuten wieder.
  Bei einem begonnenen Formular im sichtbaren Tab erneuert das Widget das Token dann automatisch.
  Bleibt das Formular unberührt, startet die nächste Prüfung erst bei Benutzung.
  Kommt die Seite über „Zurück“ aus dem Speicher des Browsers, verwirft das Widget das Token (mit
  `expired()`) und prüft neu; manuelle Widgets warten auf `execute`.
- Auch ohne eigene Callbacks hält das Widget ein zu frühes Absenden im automatischen Modus an.
  Die Statuszeile meldet sofort, dass noch nichts gesendet wurde, und bittet nach erfolgreicher Prüfung
  um erneutes Absenden. Das Widget sendet keine Eingaben nachträglich von selbst.
  Die Meldungen folgen der nächsten `lang`-Angabe (Englisch bei `en` oder z. B. `en-GB`, sonst Deutsch).
  Bei Ausfall versucht das Widget es nach 2, 5 und 15 Sekunden erneut, dann bei der nächsten Eingabe.
  Telefon und E-Mail als Alternative direkt auf der Seite anbieten, auch ohne JavaScript.
- Für manuelle Einbindung `?render=explicit` verwenden. Nach dem Laden startet
  `const id = turnstile.render("#guard", {sitekey, action: "contact", callback: ready})` sofort.
  Mit `execution: "execute"` beginnt die Prüfung erst bei `turnstile.execute(id)`.
  Weitere Optionen: `"expired-callback"` und `"error-callback"`. Nach abgelehntem Versand `turnstile.reset(id)`
  aufrufen. Das leert das Feld und bricht laufende Arbeit ab. Manuelle Widgets warten wieder auf `execute`.
  `turnstile.getResponse(id)` liefert das Token, `turnstile.isExpired(id)` ob es abgelaufen ist, `turnstile.remove(id)`
  nimmt das Widget samt Feld wieder heraus (etwa beim Schließen eines Formulars).
  Statt der ID gehen Selektor, Element oder für das erste Widget kein Argument. Mehrere Formulare auf einer Seite
  teilen sich ein Skript; es darf auch erst bei Bedarf eingefügt werden.
- HTTPS (lokal auch Loopback) verwenden. In der Content Security Policy den Skripthost unter `script-src`,
  den API-Host unter `connect-src` und `blob:` unter `worker-src` erlauben. Die Website muss in `hosts` stehen.
  Ein Gastsystem kann `verification::WIDGET` als `text/javascript` unter eigener Adresse ausliefern.
  Standard ist `/v1/` am Skripthost. Am Skript legt etwa `data-api-base="https://guard.example.org/custom/v1/"`
  eine andere API-Adresse fest.

### Siegel im Absendeknopf

Das Widget setzt ein gezeichnetes Siegel vorne in den ersten Absendeknopf (`<button>`) des Formulars: leere Ringe in
Ruhe, wachsende Linien während der Prüfung, ein geschlossenes Siegel mit Haken, wenn sie bestanden ist, und ein
gerissenes mit Kreuz, wenn sie nicht möglich ist. Die Knopfbeschriftung bleibt Sache der Seite. Bei reduzierter
Bewegung stehen nur die Endbilder. `<input type="submit">` und Formulare ohne Absendeknopf bekommen kein Siegel.

**Ausblenden:** `data-seal="off"` am Widget oder `seal: "off"` bei `turnstile.render`.

**Gestalten:** im Stylesheet der Seite über `.torwache-seal`. Ohne Angabe ist es 42 px groß und nimmt die Textfarbe
des Knopfs an; auf dunklen Knöpfen ist jede dritte Linie hellgrün, sonst einfarbig.

```css
.torwache-seal {
  width: 34px;
  height: 34px;
  color: #ffffff;                  /* Linien, Haken */
  --torwache-seal-accent: #bfe8cf; /* jede dritte Linie */
}
```

`data-state` unterscheidet `idle`, `running`, `done` und `unavailable`.

### Statuszeile anpassen

Mit `data-status` am Widget oder `status` bei `turnstile.render` wählen Sie die Anzeige je Formular.
Die Option im JavaScript hat Vorrang.

**Für alle Formulare abschalten:** `done_message = "off"` in `[defaults]` oder je Einbindung (`"on"` ist Standard),
im laufenden Dienst mit `PATCH /admin/v1/defaults` oder `…/integrations/{name}` und `{"done_message": "off"}`
(MCP `set_defaults`, `set_integration`). Dann wirkt `hide-complete` auf allen Seiten, deren Formular selbst nichts
angibt, ohne den eingebauten Code zu ändern; schon offene Seiten folgen mit ihrer nächsten Prüfung. Fehler und die
Bitte, noch einmal abzusenden, bleiben sichtbar.

**Die Zeile bleibt trotz `"off"` stehen?** Eine Angabe am Formular (`data-status`, `status`) hat Vorrang. Der frühere
Einbau-Code dieser Anleitung enthielt `data-status="visible"`: Dieses Attribut auf Ihren Seiten entfernen.

Vor einem Rückweg auf ein älteres Image den Wert mit `{"done_message": null}` zurücknehmen (bei Vorgaben und jeder
Einbindung, die ihn setzt), sonst startet das ältere Image nicht.

Bei einer erfolgreichen Prüfung unter einer Sekunde bleibt die Zeile wie bisher leer.

| Wert | Während der Prüfung | Nach Abschluss |
| --- | --- | --- |
| `visible` (ohne Angabe bei `done_message = "on"`; auch bei unbekanntem Wert) | sichtbar | sichtbar |
| `hide-complete` | sichtbar | nur für Screenreader |
| `screen-reader` | nur für Screenreader | nur für Screenreader |

Fehler, erneute Versuche und die Bitte, noch einmal abzusenden, bleiben immer sichtbar.
Das Widget behält die Live-Region mit `role="status"`. Bitte weder das Element noch seinen
Container mit `display: none` oder `aria-hidden` ausblenden.

Das [Newsletter-Beispiel](browser/newsletter.html) nutzt die eingebettete Skriptadresse
und blendet die Zeile nach Abschluss aus. Den Beispielschlüssel durch den öffentlichen
Schlüssel des jeweiligen Eingangswegs ersetzen. Der Server prüft die Aktion `signup`.

```html
<div class="cf-turnstile" data-sitekey="sk_contact_0001" data-action="signup"
     data-status="hide-complete"></div>
<script src="/protection/api.js" data-api-base="/protection/v1/" defer></script>
```

Bei manuellem Einbau geht beispielsweise
`turnstile.render("#guard", {sitekey, action: "signup", status: "screen-reader"})`.
Mit der Klasse `.torwache-status` lässt sich die Zeile im Stylesheet der Seite gestalten.
Das folgende Beispiel nutzt eine eigene Farbvariable der Seite und fällt auf die Textfarbe zurück.

```css
.torwache-status {
  color: var(--status-color, currentColor);
  font-size: 0.95rem;
}
.torwache-status[data-state="running"] { font-weight: 600; }
.torwache-status[data-state="unavailable"] { font-weight: 700; }
```

`data-state` unterscheidet `idle` (leer), `running`, `done`, `retry` (erneuter Versuch),
`unavailable` (Ausfall), `blocked` (zu früh abgesendet) und `resubmit` (erneut absenden).

### Formular prüfen und testen

**Auf dem Formularserver** die Prüfadresse auf `POST /turnstile/v0/siteverify` am eigenen Dienst und das
Secret umstellen. `secret` und `response` (Wert von `cf-turnstile-response`) als JSON, URL-kodierte Formulardaten
oder Multipart senden. Das Secret bleibt auf dem Server. Nur annehmen, wenn `success` wahr ist **und**
`hostname` und `action` zur erwarteten Einbindung passen (ohne Aktion verwendet das Widget `default`).
Jedes Token gilt insgesamt einmal, auch beim Wechsel zwischen den beiden Prüfwegen.
`error-codes` ist bei Erfolg leer. Bei Ablehnung Eingaben erhalten und erneut lösen lassen.
HTTP 503 mit `internal-error` bedeutet, dass die Prüfung nicht verfügbar ist.

**Browsertests:** Nach `cargo build -p service` im Verzeichnis `browser/` einmal `npm ci` und
`npx playwright install chromium firefox webkit`, dann `npm test`. Formularserver und Dienst laufen lokal
auf freien Ports, alle Listenquellen sind aus. Die Tests senden das Kontaktformular und das
Newsletter-Beispiel und prüfen die Antwort serverseitig. Mit `SHOTS=/tmp/widget npm test` schreibt
Chromium Bilder der Zustände.
Alle Ansichten der Verwaltungsseite auf Handy, Tablet, Rechner, quer und mit 200 % Zoom, hell und dunkel, leer, voll, ladend,
mit Fehler und ohne Verbindung, dazu je Ansicht den Vorlesebaum (`*.aria.txt`), erzeugt der Lauf „Management page screenshots“ bei GitHub (von Hand oder per Push auf
einen Zweig `shots/…`; Ergebnis als Artefakt).

**Lokaler Vergleich der Schutzregeln.** Nach der Installation im Verzeichnis `browser/` auf macOS
oder Linux `npm run check:local` ausführen und `local-results/report.html` öffnen. Das baut den
Release-Stand, startet die Testseite und den eigenen Dienst und schickt dreizehn Bot-Klassen sowie simulierte
Besucher dagegen, je einmal mit Standardwerten und strenger.
**Welche Bots wie weit kommen und was dagegen hilft:** [Bot-Simulation vom 25.12.2026](berichte/torwache-bottest-2026-12-25/).

## Hinweis auf Automatisierung

Das Widget meldet `automation`, wenn der Browser `navigator.webdriver` setzt oder sich selbst `HeadlessChrome` nennt
(auch wenn ein Startparameter das erste versteckt). **Das ist ein Hinweis, kein Schutz:** Er ist eine Selbstauskunft.
Ein eigenes Programm, ein Chromium mit sichtbarem Fenster oder mit geändertem User-Agent wird nicht erkannt. Im
Standard wird er nur gezählt (`automation = { mode = "count" }`).

## IP-Listen

Der Dienst lädt die Listen selbst (Tor stündlich, die anderen täglich) und behält sie nur auf seinem Volume. Eine neue
Fassung gilt erst nach der Prüfung, sonst bleibt die letzte gute; nach 7 Tagen ohne neue Fassung zählt die Liste nicht.

**Die Listen sperren nie.** Je Einbindung stellt man ein, was ein Treffer bewirkt:

| `ip_lists.tor`, `.spamhaus_drop`, `.datacenter` | Wirkung |
|---|---|
| `"off"` | nicht ausgewertet, nicht gezählt |
| `"count"` (Standard) | nur gezählt |
| `"raise"` | gezählt, die Aufgabe bekommt `extra_bits` (Standard 2) mehr; sehr viele Anfragen der ganzen Liste: 4 Bit |

**Flut aus einer Liste:** Wer auf viele Adressen verteilt sendet, bleibt unter der Rate je Adresse. Bei `raise` zählt
darum auch die Liste als Ganzes: ab `rate.slow_at` (128) Aufgaben je `rate.window_s` (5 Minuten) und Einbindung kosten
ihre Adressen 4 Bit mehr statt 2 (16-fache statt 4-fache Arbeit), Zähler `tor_slowed` usw. Das trifft in dieser Zeit
auch echte Besucher von derselben Liste, abgewiesen wird niemand. Mit `rate.mode = "off"` entfällt das.

**Grenze:** Listen halten niemanden auf, der die Aufgabe rechnet; sie machen es nur teurer. Im Standard `count` ändert
ein Treffer nichts.

Eigene Adressen (z. B. das Büro) stehen in `exempt_ips`; für sie zählt keine Liste und keine Rate. Wird eine Liste
mit `off` nicht geladen, lässt sie sich nicht einschalten.

Die [Zahlen](#verwaltung) enthalten je Einbindung `tor_hit` (Aufgaben von der Liste), `tor_raised` (davon erschwert), `tor_slowed` (wegen Flut stark erschwert)
und `tor_solve_hit` (Lösungen von der Liste), ebenso für `spamhaus_drop` und `datacenter`. Spamhaus DROP: © The Spamhaus Project SLU;
die ©-Zeile mit Datum bleibt in der abgelegten Datei. Weitere Quellen und Bedingungen: [NOTICE](NOTICE).

- [Konzept](KONZEPT.md)
- [Konzept als PDF](KONZEPT.pdf)

PDF neu bauen: `typst compile --root . konzept.typ KONZEPT.pdf`

Schrift: Helvetica Neue (macOS), ersatzweise [Inter](https://github.com/rsms/inter) (auf anderen Systemen vorher installieren oder mit
`--font-path <Ordner>` angeben). Code: Menlo, ersatzweise das in Typst enthaltene DejaVu Sans Mono. Warnungen zu Helvetica Neue und Menlo sind dann
normal. **Fehlt auch Inter, bleibt der Fließtext leer**, ohne Fehlermeldung.

Lizenz: AGPL-3.0-only, siehe [LICENSE](LICENSE). Cloudflare und Turnstile sind Marken ihrer Inhaber; dieses Projekt gehört nicht zu Cloudflare.
