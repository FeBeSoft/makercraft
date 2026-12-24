// Gabarit papier à l'échelle 1 (modèle livré, t270) : le contour de la pièce et la croix du
// zéro, sur plusieurs feuilles si le brut est plus grand qu'une page. À imprimer à 100 %, sans
// ajustement à la page. Les données arrivent en JSON dans sys.inputs.
#let d = json(bytes(sys.inputs.donnees))
// texte dans la langue choisie ; les mots entre accolades sont remplacés par leur valeur
#let t(s, ..v) = v.named().pairs().fold(d.textes.at(s, default: s), (r, x) => r.replace("{" + x.at(0) + "}", str(x.at(1))))
#let marge = 10
#let pw = 210 - 2 * marge
#let ph = 297 - 2 * marge
#let w = d.brut.at(0)
#let h = d.brut.at(1)
#let nx = calc.max(1, calc.ceil(w / pw))
#let ny = calc.max(1, calc.ceil(h / ph))

#set document(title: t("Gabarit {projet}", projet: d.projet), author: "MakerCraft")
#set page(paper: "a4", margin: marge * 1mm)
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 7pt, lang: d.langue)

#let pt(p) = (p.at(0) * 1mm, (h - p.at(1)) * 1mm)

#let dessin = {
  place(top + left, rect(width: w * 1mm, height: h * 1mm, stroke: (paint: gray, thickness: 0.4pt, dash: "dashed")))
  for c in d.contours {
    let pts = c.points
    if pts.len() >= 2 {
      let segs = (curve.move(pt(pts.at(0))),)
      for p in pts.slice(1) {
        segs.push(curve.line(pt(p)))
      }
      if c.ferme {
        segs.push(curve.close())
      }
      place(top + left, curve(stroke: 0.5pt + black, ..segs))
    }
  }
  let (zx, zy) = pt(d.zero)
  place(top + left, dx: zx - 8mm, dy: zy, line(length: 16mm, stroke: 0.6pt + red))
  place(top + left, dx: zx, dy: zy - 8mm, line(angle: 90deg, length: 16mm, stroke: 0.6pt + red))
  place(top + left, dx: zx + 1.5mm, dy: zy + 1mm, text(fill: red)[X0 Y0])
}

#for j in range(ny) {
  for i in range(nx) {
    if i + j > 0 { pagebreak() }
    if i + j == 0 {
      place(top + left, dy: -7mm, stack(dir: ltr, spacing: 2mm, line(length: 50mm, stroke: 1pt), t("ce trait mesure 50 mm : sinon, réimprimer à 100 %")))
    }
    place(bottom + right, dy: 7mm, t("{projet} - brut {l} x {h} mm - échelle 1 - feuille {feuille} / {total} (colonne {colonne}, rangée {rangee} depuis l'arrière) - {date}", projet: d.projet, l: w, h: h, feuille: j * nx + i + 1, total: nx * ny, colonne: i + 1, rangee: j + 1, date: d.date))
    box(width: pw * 1mm, height: ph * 1mm, clip: true, stroke: 0.2pt + gray, place(top + left, dx: -i * pw * 1mm, dy: -j * ph * 1mm, box(width: w * 1mm, height: h * 1mm, dessin)))
  }
}
