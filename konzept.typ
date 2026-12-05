#import "@preview/cmarker:0.1.6"
#set page(paper: "a4", margin: (x: 18mm, y: 18mm), numbering: "1 / 1")
#set text(font: ("Helvetica Neue", "Inter"), size: 9.5pt, lang: "de", fallback: false)
#show raw: set text(font: ("Menlo", "DejaVu Sans Mono"), size: 8.5pt)
// Helvetica Neue hat keinen Pfeil
#show "→": set text(font: ("Menlo", "DejaVu Sans Mono"))
#set table(stroke: 0.4pt + luma(170), inset: 4pt)
#set table.cell(breakable: false)
#show table.cell.where(y: 0): set text(weight: "bold")
#show table: set text(size: 8pt, hyphenate: true)
#show heading: set block(above: 1.2em, below: 0.7em)
#show link: set text(fill: rgb("#1f4e99"))

#cmarker.render(read("KONZEPT.md"), smart-punctuation: false)
