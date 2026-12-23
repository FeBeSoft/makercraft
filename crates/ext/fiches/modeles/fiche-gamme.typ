// Fiche de gamme de MakerCraft (modèle livré) : ce qu'il faut avoir sous les yeux à la machine.
// Les données arrivent en JSON dans sys.inputs ; copiez ce fichier dans le dossier des modèles
// (Options > Fiches et documents) pour l'adapter.
#let d = json(bytes(sys.inputs.donnees))
#let orange = rgb("#E87A14")
#let gris = rgb("#6B717C")

#set document(title: "Fiche de gamme " + d.projet, author: "MakerCraft")
#set page(paper: d.papier, flipped: d.paysage, margin: 12mm)
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 10pt, lang: "fr")

#grid(
  columns: (1fr, auto),
  align: (left + horizon, right + horizon),
  [
    #text(20pt, weight: "bold", fill: orange)[#d.projet]
    #linebreak()
    #text(fill: gris)[Fiche de gamme - #d.machine]
  ],
  if d.qr { image("qr.svg", width: 20mm) },
)
#line(length: 100%, stroke: 1.2pt + orange)

#grid(
  columns: (1fr, 1fr),
  gutter: 8mm,
  [
    #text(11pt, weight: "bold", fill: orange)[Préparation]
    #table(
      columns: (auto, 1fr),
      stroke: none,
      inset: (x: 4pt, y: 3pt),
      text(fill: gris)[Brut], [#d.brut],
      text(fill: gris)[Matière], [#d.matiere],
      text(fill: gris)[Zéro pièce], [#d.zero],
      text(fill: gris)[Durée estimée], [#d.duree],
      ..if d.cout != "" { (text(fill: gris)[Coût de revient], [#d.cout]) },
    )
    #if d.brides.len() > 0 [
      #text(11pt, weight: "bold", fill: orange)[Bridage]
      #linebreak()
      #d.brides.join(linebreak())
    ]
    #v(3mm)
    #text(11pt, weight: "bold", fill: orange)[Outils]
    #linebreak()
    #d.outils.join(linebreak())
  ],
  [
    #if d.photo {
      align(center, image(d.photo_fichier, width: 100%, height: 70mm, fit: "contain"))
    }
  ],
)

#v(3mm)
#text(11pt, weight: "bold", fill: orange)[Parcours, dans l'ordre]
#table(
  columns: (auto, 1fr, auto, 1fr, auto, auto, auto),
  stroke: 0.4pt + gris,
  inset: (x: 4pt, y: 3pt),
  table.header(..("", "Parcours", "Type", "Outil", "Profondeur", "Durée", "Fait").map(t => text(fill: gris, weight: "bold")[#t])),
  ..d.parcours.map(p => ([#p.ordre], [#p.nom], [#p.genre], [#p.outil], [#p.profondeur], [#p.duree], box(width: 3.5mm, height: 3.5mm, stroke: 0.6pt + gris))).flatten()
)

#if d.vigilance.len() > 0 [
  #v(3mm)
  #text(11pt, weight: "bold", fill: orange)[Points de vigilance]
  #list(..d.vigilance.map(v => [#v]))
]

#place(bottom + left, text(8pt, fill: gris)[Fiche éditée le #d.date par #d.logiciel])
