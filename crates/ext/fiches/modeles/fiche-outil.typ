// Fiche outil de MakerCraft (modèle livré). Les données arrivent en JSON dans sys.inputs ;
// copiez ce fichier dans le dossier des modèles (Options > Fiches et documents) pour l'adapter.
#let d = json(bytes(sys.inputs.donnees))
// texte dans la langue choisie ; les mots entre accolades sont remplacés par leur valeur
#let t(s, ..v) = v.named().pairs().fold(d.textes.at(s, default: s), (r, x) => r.replace("{" + x.at(0) + "}", str(x.at(1))))
#let orange = rgb("#E87A14")
#let gris = rgb("#6B717C")

#set document(title: t("Fiche outil T{numero}", numero: d.numero), author: "MakerCraft")
#set page(paper: d.papier, flipped: d.paysage, margin: 12mm)
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 10pt, lang: d.langue)

#grid(
  columns: (1fr, auto),
  align: (left + horizon, right + horizon),
  [
    #text(28pt, weight: "bold", fill: orange)[T#d.numero]
    #if d.perso != "" [ #h(6pt) #text(13pt, fill: gris, t("n° {perso}", perso: d.perso)) ]
    #linebreak()
    #text(15pt, weight: "bold")[#d.nom]
    #linebreak()
    #text(fill: gris)[#d.forme]
  ],
  if d.qr { image("qr.svg", width: 26mm) },
)
#line(length: 100%, stroke: 1.2pt + orange)

#grid(
  columns: (1fr, 1fr),
  gutter: 10mm,
  [
    #text(11pt, weight: "bold", fill: orange, t("Cotes"))
    #table(
      columns: (auto, 1fr, auto),
      stroke: none,
      inset: (x: 4pt, y: 3pt),
      ..d.cotes.map(c => (text(weight: "bold")[#c.code], text(fill: gris)[#c.nom], [#c.valeur])).flatten()
    )
    #v(4mm)
    #text(11pt, weight: "bold", fill: orange, t("Achat et stock"))
    #table(
      columns: (auto, 1fr),
      stroke: none,
      inset: (x: 4pt, y: 3pt),
      ..d.achat.map(l => (text(fill: gris)[#l.at(0)], [#l.at(1)])).flatten()
    )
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
