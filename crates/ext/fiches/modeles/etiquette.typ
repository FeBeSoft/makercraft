// Étiquette d'outil de MakerCraft (modèle livré), 50 x 25 mm, à imprimer à 100 %. Copiez ce
// fichier dans le dossier des modèles (Options > Fiches et documents) pour l'adapter : la taille
// de l'étiquette se change dans la ligne « set page ».
#let d = json(bytes(sys.inputs.donnees))

#set document(title: "Étiquette T" + str(d.numero), author: "MakerCraft")
#set page(width: 50mm, height: 25mm, margin: 0mm)
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 7pt, lang: "fr")
#set par(leading: 0.35em, spacing: 0.5em)

#place(top + left, dx: 0.5mm, dy: 0.5mm, rect(width: 49mm, height: 24mm, radius: 2mm, stroke: 0.4mm + black))
#if d.qr { place(top + right, dx: -2mm, dy: 2mm, image("qr.svg", width: 13mm)) }
#place(top + left, dx: 3mm, dy: 2.5mm, box(width: if d.qr { 31mm } else { 44mm })[
  #text(24pt, weight: "bold", top-edge: "cap-height", bottom-edge: "baseline")[T#d.numero]
  #if d.perso != "" [ #h(2pt) #text(8pt)[n° #d.perso] ]
])
// le nom tient sur deux lignes au plus, le reste est coupé
#place(top + left, dx: 3mm, dy: if d.qr { 15.2mm } else { 11.5mm }, box(width: 44mm, height: 5.4mm, clip: true, text(weight: "bold")[#d.nom]))
#place(bottom + left, dx: 3mm, dy: -1.6mm, text(6.5pt)[#d.cotes #if d.pince != "" [ · pince #d.pince ]])
