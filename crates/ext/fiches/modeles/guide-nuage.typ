// Guide « Ranger ses projets dans le Nuage » (modèle livré), une page A4.
#let d = json(bytes(sys.inputs.donnees))
#let orange = rgb("#E87A14")
#let gris = rgb("#6B717C")

#set document(title: "Ranger ses projets dans le Nuage", author: "MakerCraft")
#set page(paper: "a4", margin: (x: 18mm, top: 15mm, bottom: 14mm))
#set text(font: ("Segoe UI", "Libertinus Serif"), size: 10.5pt, lang: "fr")
#set par(leading: 0.62em)

#let etape(n, titre, corps) = block(width: 100%, breakable: false, inset: (bottom: 7pt), grid(
  columns: (9mm, 1fr),
  gutter: 3mm,
  circle(radius: 4mm, fill: orange)[#align(center + horizon, text(fill: white, weight: "bold")[#n])],
  [#text(12pt, weight: "bold")[#titre] \ #corps],
))
#let saisie(t) = text(font: "DejaVu Sans Mono", size: 9pt, t)

#text(20pt, weight: "bold", fill: orange)[Ranger ses projets dans le Nuage]
#linebreak()
#text(fill: gris)[Pour le professeur. Dix minutes, une seule fois par poste.]
#line(length: 100%, stroke: 1.2pt + orange)
#v(2mm)

MakerCraft se connecte au Nuage apps.education.fr avec un mot de passe à lui, différent de celui de votre compte. S'il faut un jour le retirer, votre compte ne change pas.

#v(2mm)
#etape(1)[Ouvrir le Nuage][Connectez-vous à votre Nuage. Notez le numéro de l'adresse, par exemple 04 dans #saisie("nuage04.apps.education.fr").]
#etape(2)[Créer un mot de passe d'application][Avatar > *Paramètres personnels* > *Sécurité*. En bas, sous *Appareils et sessions*, écrivez « MakerCraft - » suivi du nom du poste, puis *Créer un nouveau mot de passe d'application*. Il ne s'affiche qu'une fois : gardez la page ouverte jusqu'à l'étape 5.]
#etape(3)[Relever l'adresse WebDAV][Dans *Fichiers*, ouvrez *Paramètres des fichiers*, en bas à gauche. L'adresse ressemble à #saisie("https://nuage04.apps.education.fr/remote.php/dav/files/identifiant/"). Sa dernière partie est votre identifiant, qui n'est pas toujours votre adresse mail.]
#etape(4)[Créer le dossier][À la racine de vos fichiers, créez un dossier *MakerCraft*.]
#etape(5)[Remplir MakerCraft][*Fichier* > *Mon espace de rangement*, étape *Connexion* : choisissez le rangement en ligne, puis collez l'adresse, l'identifiant et le mot de passe d'application. Windows garde ce mot de passe dans son Gestionnaire d'identification ; aucun fichier de MakerCraft ne le contient.]
#etape(6)[Tester la connexion][Le bouton *Tester la connexion* répond en quelques secondes et prépare les sous-dossiers.]

#block(width: 100%, inset: 9pt, radius: 4pt, stroke: 0.8pt + orange)[
  #text(weight: "bold", fill: orange)[À ne pas faire] \
  N'envoyez ce mot de passe à personne, même à un collègue qui vous dépanne. Ne photographiez pas non plus le QR code affiché à côté : il le contient.
]

#v(2mm)
#text(12pt, weight: "bold")[Retirer un poste]

Poste volé, prêté ou remplacé : dans *Sécurité*, retirez la ligne « MakerCraft - » qui porte son nom.

#text(12pt, weight: "bold")[Si ça ne marche pas]

#table(
  columns: (auto, 1fr),
  stroke: 0.4pt + gris,
  inset: 5pt,
  [Erreur 401], [L'identifiant est faux, ou le mot de passe est celui du compte au lieu de celui de l'étape 2.],
  [Erreur 404], [Le numéro du Nuage est faux, ou le dossier MakerCraft n'existe pas.],
  [Pas de réponse], [Le réseau de l'établissement bloque peut-être l'accès. Essayez depuis un autre réseau.],
)

#place(bottom + left, text(8pt, fill: gris)[Édité le #d.date par #d.logiciel])
