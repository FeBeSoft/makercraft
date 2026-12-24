// Fiche accessoire de MakerCraft (modèle livré). Les données arrivent en JSON dans sys.inputs ;
// copiez ce fichier dans le dossier des modèles (Options > Fiches et documents) pour l'adapter.
#let d = json(bytes(sys.inputs.donnees))
// texte dans la langue choisie ; les mots entre accolades sont remplacés par leur valeur
#let t(s, ..v) = v.named().pairs().fold(d.textes.at(s, default: s), (r, x) => r.replace("{" + x.at(0) + "}", str(x.at(1))))
#let orange = rgb("#E87A14")
#let gris = rgb("#6B717C")

#set document(title: t("Fiche accessoire {nom}", nom: d.nom), author: "MakerCraft")
#set page(paper: d.papier, flipped: d.paysage, margin: 12mm)
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 10pt, lang: d.langue)

#grid(
  columns: (1fr, auto),
  align: (left + horizon, right + horizon),
  [
    #text(20pt, weight: "bold", fill: orange)[#d.nom]
    #linebreak()
    #text(fill: gris)[#d.famille]
  ],
  if d.qr { image("qr.svg", width: 22mm) },
)
#line(length: 100%, stroke: 1.2pt + orange)

#grid(
  columns: (1fr, 1fr),
  gutter: 10mm,
  [
    #text(11pt, weight: "bold", fill: orange, t("Stock et achat"))
    #table(
      columns: (auto, 1fr),
      stroke: none,
      inset: (x: 4pt, y: 3pt),
      ..d.lignes.map(l => (text(fill: gris)[#l.at(0)], [#l.at(1)])).flatten()
    )
    #if d.outils.len() > 0 [
      #v(4mm)
      #text(11pt, weight: "bold", fill: orange, t("Utilisé par"))
      #linebreak()
      #d.outils.join(linebreak())
    ]
  ],
  [
    #if d.photo {
      align(center, image(d.photo_fichier, width: 100%, height: 60mm, fit: "contain"))
    } else {
      align(center + horizon, box(width: 100%, height: 60mm, stroke: 0.6pt + gris, radius: 4pt)[#text(fill: gris, t("Pas de photo"))])
    }
    #if d.remarque != "" [
      #v(4mm)
      #text(11pt, weight: "bold", fill: orange, t("Remarque"))
      #linebreak()
      #d.remarque
    ]
  ],
)

#place(bottom + left, text(8pt, fill: gris, t("Fiche éditée le {date} par {logiciel}", date: d.date, logiciel: d.logiciel)))
