# Verwaltungs-PWA: Konzept (Fassung 2)

Konzept für die Management-PWA des Eigenbetriebs (KONZEPT.md Abschnitt 15, Paket 7). Noch kein Bau.

- `concept.html`: Quelle des Konzepts, `concept.pdf`: gedruckte Fassung für das Review.
- `mockups.html`: statische Mockups, Aufruf mit `?screen=<name>&theme=light|dark&scroll=<px>` (Namen: Schlüssel von `screens` in der Datei).
- `images/`: daraus gerenderte Bilder (Rechner 1280 px, Handy 390 px, jeweils doppelte Auflösung).

Neu erzeugen mit einem Chromium ohne Fenster, zum Beispiel:

```sh
chrome --headless --hide-scrollbars --force-device-scale-factor=2 --window-size=1280,860 \
  --screenshot=images/01-overview-desktop-light.png "file://$PWD/mockups.html?screen=overview&theme=light"
chrome --headless --no-pdf-header-footer --print-to-pdf=concept.pdf "file://$PWD/concept.html"
```
