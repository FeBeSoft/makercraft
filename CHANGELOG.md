# Journal des modifications - MakerCraft

Toutes les modifications notables de MakerCraft sont notées ici, de la plus récente à la plus
ancienne. La rubrique « Non publié » se remplit au fil des commits ; à chaque version, elle
devient la note de version (`docs/versions/`).

*All notable changes to MakerCraft are listed here, newest first. Each section ends with a
short English summary.*

Rubriques : **Ajouté**, **Modifié**, **Corrigé**, **Retiré**, **Amont** (projets greffés ou portés).

## Non publié

## v0.4.1 bêta 20261225

### Ajouté

- Imbrication : ranger sur une plaque vide des pièces venues d'autres projets `.mkc`. Les fichiers sont liés,
  pas recopiés : une pièce modifiée se met à jour sur la plaque. Un fichier manquant bloque l'écriture.
- Simulation : chronomètre du temps d'usinage, pour le programme, un parcours ou quelques blocs, avec lecture
  en temps réel ou accélérée.
- Perçage : le diamètre des trous se change dans l'assistant, sans toucher au dessin.
- Dessin : l'ordre des contours se règle à la souris dans la liste.
- Vues 3D : la vue se déplace, et les gestes de souris se règlent dans Options > Général > Souris : un profil
  personnel rempli avec ceux de CATIA, ou ceux de SolidWorks, Fusion, Tinkercad, Blender, avec le sens et la vitesse de la molette.
- Vues 3D : quatre petites icônes en haut rappellent les gestes et s'allument quand on les fait.
- G-code : le choix entre arcs et petits segments est retenu pour chaque machine, avec la finesse des segments.
- Simulation : les coupes le long de X et de Y se montrent ensemble.
- Texte à usiner : une fenêtre par étapes, qui ouvre ensuite le parcours choisi (gravure, poche, détourage).
- Ponts : une vue de dessus dans l'assistant, avec la fraise et la place de chaque pont.
- Dessin en boucle : les dernières cotes tapées servent aux formes suivantes, jusqu'à en taper d'autres.
- Martyr de la 3018 : posé d'office sur un projet neuf, avec ses vis. Deux modèles au choix.
- Aide : une page explique les extensions d'Options, avec leurs commandes.
- Aide : un guide pour traduire MakerCraft dans une autre langue.
- Changer d'atelier : les ateliers prévus apparaissent en gris, Tutorat et Ma classe en mode prof ou maker.

### Modifié

- Écran d'ouverture : la langue se choisit en bas à gauche, sous un titre écrit en français et en anglais.
- Options, Mode d'utilisation : « Maker seulement » est coché au départ. Un poste déjà réglé en prof ou élève,
  ou protégé par un mot de passe, ne change pas.
- Saisie des nombres : le point et la virgule se valent, le signe tapé devient celui de la langue.
- Vue 3D du brut : la table de la 3018 a son vrai profilé d'aluminium à rainures en T, et le martyr montre ses
  trous fraisés et ses vis.
- Copies d'une même couleur en 2D et en 3D, distincte du dessin ; à l'étape Imbrication, une couleur par copie.
- Assistants des parcours : les mêmes étapes partout (contours, type, outil, profondeurs, ébauche, finition,
  ponts), avec un aperçu du dessin où l'on choisit les contours d'un clic. Le perçage a son étape Parcours, et
  un clic sur l'aperçu passe de la coupe au relief.
- G-code : le nom de fichier proposé n'a plus d'accents.
- Assistant Perçage : nouvelles vignettes en coupe des 9 types de trou, la surface usinée en orange, l'outil
  en bleu.
- Calibrage : un bouton à icône par opération, à la place de « Commencer ».
- Fichiers récents : un fichier disparu quitte la liste tout seul, et une corbeille retire une ligne.
- Interface Charly dans Options : titre et ampoule d'aide, et « Mettre à jour » quand une version attend.

### Corrigé

- Imbrication : « erreur interne » du moteur avec les rotations libres. Le calcul repart tout seul, et le message
  dit quoi changer s'il n'aboutit pas.
- Dessin : un rectangle arrondi ou chanfreiné garde ses coins quand on change sa taille.
- Étape Brut : le groupe « Montrer » agit sur la 2D comme sur la 3D, et ne laisse plus de trait derrière lui.
- Options : en « Maker seulement », le mot de passe du professeur ne s'affiche plus.
- Imbrication : une copie qui dépasse du brut est signalée, aussi pour les pièces d'autres projets.
- Simulation 3D : bords des trous et des contours nets, sans marches ni facettes.
- Simulation 3D : là où la fraise a traversé, la plaque est ouverte ; en fin de découpe, seuls les ponts restent.

*Same step-by-step scheme for every toolpath and for text, clickable drawing preview, arcs or segments kept per
machine, X and Y sections together, nesting of parts linked from other `.mkc` projects, machining stopwatch, drilled diameter independent from the
drawing, outlines sorted by dragging, 3D panning, sharp hole edges and see-through cuts in the 3D simulation,
real 3018 table profile in the 3D view.*

## v0.4.0 bêta 20261224

### Ajouté

- Interface en anglais, au choix dans Options > Général > Interface. « Automatique » suit la langue
  de Windows. L'aide s'ouvre dans la même langue.
- Fichiers de langue : poser un `langues/<code>.tsv` à côté de l'exe ajoute une langue, sans
  recompiler. `langues/modele.tsv` est le fichier à remplir, il s'ouvre dans Excel. Un texte pas
  encore traduit s'affiche en anglais.
- Banque d'outils : 6 fraises à chanfreiner Ferrex 90°, Ø 6,3 à 20,5 mm, et vitesse maxi par outil :
  les vitesses proposées ne la dépassent pas, et la vérification avant envoi la contrôle.
- Fiches PDF (outil, accessoire, gamme, gabarit, guide du Nuage) et étiquettes dans la langue choisie,
  comme les noms des outils, matières et machines fournis. Un nom saisi à la main n'est jamais traduit.
- Affichage et saisie en pouces (Options > Général) : dessin et ligne de commande, cotes, outils, avances,
  machines, fiches PDF. Un champ accepte `1/8`, `3mm` ou `0.5in`. Les projets restent enregistrés en mm.
- G-code en pouces (G20) pour Grbl et l'ISO réglable, choisi au moment d'écrire et retenu par machine.
  G21 reste le réglage d'origine.
- Monnaie des prix au choix : celle de Windows, une liste ou un symbole saisi. Les prix déjà saisis ne
  sont pas convertis.
- Changement d'outil dans un seul fichier (Grbl) : à la pause `M0`, broche coupée, l'outil monte à 20 mm au
  moins au-dessus du martyr et va au coin de table. La machine peut bouger, on refait le Z, et
  « Reprendre » ramène l'outil à sa place.

### Modifié

- Options : la page « Classe » s'appelle maintenant « Mode d'utilisation ».
- Arrêt en deux temps (Grbl) : la machine freine avant le reset, le zéro table est gardé. Un second appui
  coupe net.
- Déconnecter est refusé pendant un programme, et quitter MakerCraft arrête d'abord la machine.

### Corrigé

- Classe : un poste protégé par un mot de passe ne pouvait plus revenir en mode maker. Le prof le fait depuis
  le menu « Mode prof » ou Options > Mode d'utilisation ; la liste et le journal sont gardés.
- Envoi Grbl : une ligne refusée met la machine en pause et demande quoi faire, au lieu de continuer.
- Envoi Grbl : si la carte ne répond plus ou si des réponses se perdent, l'envoi se fige. Avant, des lignes
  étaient comptées comme reçues au bout de 10 s et d'autres partaient.
- Redémarrage inattendu de la carte : position déclarée perdue, même hors programme.
- Équerrage ou pente impossibles à corriger : le programme ne part plus sans le demander.
- Programme en pouces : la reprise ne descend plus à 10 pouces par minute au moins (254 mm/min), l'équerrage et
  la pente de la table se corrigent, et l'unité est redite après une pause.
- Reprise à une ligne : arrosage (M7, M8) rétabli ; refusée si la broche tourne sans vitesse connue.

Envoi Grbl et G20 : essayés sur l'émulateur seulement.

*English interface, chosen in Options or following Windows. Other languages are plain TSV files placed
next to the program. Safer Grbl streaming: refused lines, silent boards and lost replies now stop the job;
two-stage stop that keeps the position; tool changes with jogging and Z reset during M0.
Inches on screen, optional G20 output, and a choice of currency.*

## v0.3.0 bêta 20261223

Rien de cette liste n'a encore servi sur une vraie machine, sauf mention contraire.

### Ajouté

- Avant l'envoi : contrôles du programme contre la machine, le brut, les brides et la banque d'outils ;
  passage à vide, essai dans une mousse, un parcours à la fois, un fichier par outil, liste à cocher.
- Brut : brides et zones fixes de la table, martyr, cales, plusieurs montages avec retournement,
  brut mesuré en quatre points.
- Outils : diamètre réel des fraises, usure par durée de coupe, amincissement du copeau. Outil de
  forme dessiné dans le projet, pour les parcours et la simulation.
- Perçage : trou étagé, perçage profond, pointage, ébavurage, profils de perçage enregistrés.
- Simulation : passes dans le vide repérées, arbre des durées, code sous la vue 2D. Reprise d'un
  programme à une ligne choisie.
- Import et export avec aperçu, pièces STL, réparation des tracés, bibliothèques d'outils de Fusion
  et de Vectric.
- Texte : cinq polices de gravure et quatre pochoirs, texte différent par copie. Incrustation en V ou
  à la fraise droite, touche de guitare.
- Machines : zéro à la sonde, procédures de calibrage guidées, équerrage et pente de la table corrigés
  à l'envoi. Caméra du réseau ou caméra USB à côté de la vue 3D.
- En classe : mode élève protégé par un mot de passe, liste d'élèves et journal chiffrés, dépôt des
  travaux, file de passage, projets rangés dans le Nuage (WebDAV), modèles.
- Fraiseuse Isel à carte IMC4 pilotée depuis l'atelier Machines. Programme ISO réglable et NCP Isel.
- Charly Robot : avec l'Interface Charly 0.2 installée, import des `.cao`, `.fao` et `.pcb`, et sortie
  `.pcb`. MakerCraft ne contient pas ces formats ; sans l'Interface, les commandes sont grisées.
- Vue 3D : table, martyr, brut, brides et dessin se masquent un par un.
- Relief : formes, image, couleurs ou pièce 3D, avec ébauche, finition et export STL.
- Pièce 3D (STEP, STL, SolidCraft) : tour, poches, trous et chanfreins reconnus, à valider un par un.
- Matières Bicouche et Dibond en tuiles ; danger des poussières et classe d'aspirateur au choix de la
  matière.
- Aide : une page par nouvelle fonction, et une section par commande de dessin qui suit la commande
  en cours.

- Écran d'ouverture : nouveau projet, modèle, ateliers et fichiers récents avec leur vignette.
- Dessin : double clic sur un outil pour le répéter jusqu'à Échap ; diamètre d'un cercle lié à son rayon.
- Imbrication : bouton « Recentrer ». Vis de bridage fraisée, lamée ou dépassante, placée par sa distance
  aux bords.
- Dessin : coins d'un rectangle modifiables dans Propriétés (rayon, chanfrein X / Y ou X / angle).
- Mises à jour : la recherche porte aussi sur l'Interface Charly, si elle est installée.

### Modifié

- Simulation 3D : matière affichée à la finesse du calcul ; trajectoires cachées au départ, un bouton les
  montre avec une teinte par profondeur.
- Table et martyr définis machine par machine, la 3018 d'abord ; plateau uni pour les autres.
- Double clic : répète aussi les points de construction et les commandes à fenêtre.
- Trou fraisé : angle choisi dans une liste. Machines et Outils : aide sous le titre de la page.

- Table de la 3018 dessinée d'après la vraie, rainures en X ; table et martyr se masquent séparément. Zone
  de bride en rouge.
- Texte posé sur le contour sélectionné, avec le choix d'un nouveau contour.
- Calibrage sur une à trois colonnes selon la largeur ; l'ampoule d'aide suit le titre de la page dans les
  ateliers Machines et Outils.
- Ponts d'attache : un contour extérieur neuf prend la taille conseillée pour la plaque et la fraise.
  Une petite pièce détourée sans pont est « à corriger », copies comptées. L'étape Imbrication montre
  les ponts de chaque pièce et les règle toutes à la fois.
- Étape Coût revue ; la fiche de gamme peut porter le coût.
- Atelier CNC : la ligne « Étape » reste visible en haut du panneau de gauche, et des onglets verticaux
  mènent à chaque carte de réglages.
- L'Interface Charly est un programme séparé, facultatif, installé depuis Options > Machines.
- Projets : `parcours.json` jusqu'à la version 9 et `brut.json` version 2, seulement si le projet
  utilise les nouveautés. Une version plus ancienne garde ces parties sans les ouvrir.

### Corrigé

- La fiche de gamme fermait l'exe d'essai quand la simulation avait déjà commencé.
- Rectangles à coins arrondis et chanfreinés : ils restaient droits si l'on cliquait avant de répondre.
- Pilotage : l'onglet Caméra restait grisé tant que la caméra n'était pas cochée dans la fiche ; il propose
  maintenant les caméras du poste.
- Caméra USB : essaie d'autres formats quand le premier est refusé, et dit en français quand une autre
  application la tient.
- Annuler un « Recentrer » ou un « Placer » remet aussi le dessin en place.
- Vis M6 du martyr de la 3018 : placées dans l'axe des rainures (15 et 22,5 mm des bords).
- Vue en coupe : la matière est vraiment ouverte en 3D, et le profil d'une plaque mince se lit.
- Aide : plus de page introuvable quand le livre livré est plus ancien que le logiciel. Options : la barre
  de gauche défile.
- Interface Charly, Options > Machines : le bouton cherche la version publiée et passe sur « À jour », grisé,
  si elle est déjà installée ; il ne propose plus de réinstaller la même.
- Interface Charly : sa fenêtre se déplace, se replie et se ferme par une croix, au lieu de rester au milieu
  de l'écran ; MakerCraft n'attend plus le lancement du programme.
- Défauts d'affichage relevés sur les captures de la 0.2.1.
- La version de SolidCraft inscrite dans les projets était restée à 0.61.0.

### Amont

- Ajout de `solidcraft-design-preview` (v0.68.0) et de `nokhwa` 0.10.11 (Apache-2.0, Windows).

*English summary: safety checks before sending, fixtures and multiple setups, probing and guided calibration,
network and USB cameras, classroom mode, Isel IMC4 and NCP, Charly Robot files (through the separate
Charly Interface), relief carving, features recognised in a 3D part. None of it has cut a real part yet.*

## v0.2.1 bêta 20261220

La 0.2.0 bêta 20261220 n'a pas été publiée : elle a été essayée, corrigée et devient la 0.2.1.

### Ajouté

- Aide contextuelle sous le titre de chaque étape : le début de la page dans une zone bordée de
  règles ; un clic ou Maj+F1 ouvre la page entière dans une fenêtre. L'ampoule après le titre la
  masque (« Je maîtrise ») ou la fait revenir ; Options, Général, liste les aides masquées, à
  remettre une par une ou toutes d'un coup. Nouvelles pages : correction de rayon, résultat raté,
  simulation, réglages Grbl et entretien.
- Étape Coût, entre Imbrication et Simulation : durée estimée par outil et par parcours, coût de
  revient (matière au m², heure machine, usure des outils).
- Modèles de parcours : enregistrer les parcours d'un projet et les recharger dans un autre.
- Jeu à l'inversion mesuré au comparateur (Calibrage), noté dans la fiche et le journal de la
  machine.
- Vérification des tracés à l'étape Dessin : segments nuls, doublons, contours qui se recoupent,
  contours ouverts.
- Rectangle à coins chanfreinés et rectangle à coins arrondis (variantes du bouton Rectangle).
- Passes dans la fraisure réglables, en % de sa profondeur (10 % par défaut).
- Perçages complets : lamage, filetage à la fraise (tableau des filetages métriques), trou de
  serrure pour accrocher une pièce au mur. Z0 possible sous le brut, sur le martyr.
- Import SVG (calques compris) et import des projets Carbide Create `.c2d` dans l'atelier CNC.
- Image de fond dans le dessin : mise à l'échelle par sa largeur, calage sur le brut, opacité, et
  vectorisation en contours fermés.
- Simulation d'enlèvement de matière : pièce usinée en 2D et en 3D, rejeu bloc par bloc avec le code
  affiché, vitesse réglable, vue en coupe en X ou en Y, bilan (volume enlevé, rapides dans la
  matière, passes à vide), durée de chaque parcours.
- Fiche de gamme A4 (brut, bridage, zéro, outils, parcours dans l'ordre, durée, vigilance) et gabarit
  papier à l'échelle 1 à poser sur le brut. Programme « contrôle du brut » : tour du brut broche
  arrêtée, pause à chaque coin.
- Brut placé sur la table (9 positions et un décalage), zéro pièce sur 9 points du brut, sens du fil
  du bois.
- Atelier Machines : onglet Réglages Grbl (les `$$` expliqués en français, modification, sauvegarde
  et restauration, écarts avec la fiche de la machine) et onglet Entretien et journal (heures de
  broche, rappels d'entretien, journal des usinages, alarmes, calibrages et réglages).
- Bilan d'un clic après chaque usinage, noté au journal de la machine.
- Corrections en direct pendant l'usinage : avance et broche par 10 %, rapides à 25, 50 ou 100 %.
- Noyau Isel : un `.nc` est traduit en trames `@0A` et envoyé à l'IMC4, sans Grbl.
- Imbrication : rangement « en rangées imposées » (par exemple 2 rangées), pièces gardées dans leur
  sens, une par case, calculé tout de suite.
- Copies sur la plaque : un clic sur une case du plan retire cette copie, un second la remet. Les
  projets qui en ont s'enregistrent avec la version 5 de `parcours.json`.

### Modifié

- Boutons : plus de bouton plein orange. Une commande de composant (ruban, Machines) reprend le
  bouton standard, fond sombre en relief, avec l'icône et le libellé en orange au lieu du blanc.
- Saisie des nombres : virgule ou point décimal acceptés partout, espaces ignorés.
- Durées sous la minute affichées en secondes (un perçage de quelques trous n'affiche plus « 0 min »).
- Assistant Perçage refait en étapes : trou à percer (contour dans une liste, type de trou en
  vignettes : simple, fraisé, pointage), outil, perçage, fraisure à la fraise conique si elle est
  nécessaire, valeurs de coupe en ébauche et finition. La vue en coupe du trou obtenu, fraisure
  comprise, reste à droite sur toute la hauteur et suit chaque réglage. Un trou fraisé au foret
  donne deux parcours liés (champ `link`), rouverts ensemble dans l'assistant. L'avance d'un
  perçage par interpolation se règle enfin.
- Imbrication refaite : elle ne recopie plus le dessin. Le projet garde la place de chaque copie
  (position et angle quelconque) et les parcours sont rejoués sur chacune ; les ponts, départs et
  dégagements posés à la main sont gardés. Nouvel onglet « Imbrication » après Parcours, où l'on
  reste : grille, remplir la plaque, imbriquer (sans rotation par défaut), puis copie choisie à la
  souris pour la déplacer, la tourner (angle libre, 0/90/180/270°) ou la retirer. Projets en
  version 6 de `parcours.json` dès qu'une copie est posée.
- Atelier CNC, étape Machine : un tableau des outils que la machine peut prendre remplace la vue 3D
  (magasin avec numéro T et pince, profil de la machine, reste de la banque replié au départ), avec les
  vitesses proposées pour la matière ; les outils sans vitesses pour la matière sont écartés. Un outil
  plus gros que le Ø conseillé pour la broche reste proposé, en orange, si une pince de l'atelier
  (profil ou accessoires en stock) prend sa queue ; seul celui qu'aucune pince ne tient est écarté. La matière se choisit aussi à cette étape,
  c'est la même que celle du brut. Le cube des courses devient une option, décochée au départ.
- Atelier CNC : un projet dont la machine n'est pas choisie prend celle de l'atelier pour les vitesses,
  les ponts et les outils proposés (il n'en avait aucune jusque-là).
- Atelier CNC : un nouveau projet part sur la machine de l'atelier (premier profil de la banque), avec
  ses courses.
- La « boîte à entures » s'appelle maintenant « boîte à tenons ».
- Aide : la page d'accueil annonce la bonne version.
- Calibrage : la cale s'affiche avec une virgule (« 0,1 mm »), un zéro table jamais pris est
  marqué « jamais fait ».
- Simulation 3D plus fine et plus lisible : surface deux fois plus détaillée, parois nettes, fonds
  de poche sans halo, bords en biais sans dents de scie.

### Corrigé

- Dessin : une polyligne n'affichait que son premier segment jusqu'à la fin de la commande.
- Dessin : avec l'ortho (F8), le rectangle était aplati ; l'ortho ne s'applique plus au coin
  opposé.
- Dessin : un contour fermé fait de plusieurs morceaux (lignes, arcs tracés l'un après l'autre)
  n'était pas reconnu comme fermé et ne pouvait pas être détouré.
- Aide contextuelle : le texte des listes débordait à droite du panneau.
- Machines, Entretien : la première colonne du tableau était si étroite que le conseil se coupait
  lettre par lettre.

### Amont

- CadCraft v0.21.0 vers v0.22.1, SolidCraft v0.61.0 vers v0.68.0, craft-libs (DXF, export PDF)
  sur la révision de CadCraft 0.22.1. Aucun changement d'API côté MakerCraft.

## v0.2.0 bêta 20261213 - 13/12/2026

Cinquième version test, centrée sur l'atelier CNC : parcours complets, arcs G2 / G3, texte, boîte à
tenons, copies sur la plaque et imbrication en test. Les arcs, les ponts, la fraisure des trous, la
gravure en V d'un tracé ouvert, la coupe commune et l'imbrication n'ont pas encore servi sur une
vraie machine. Notes complètes :
[docs/versions/v0.2.0-beta.20261213.md](docs/versions/v0.2.0-beta.20261213.md).

### Ajouté

- Atelier CNC : imbrication, **en test**. Les pièces du dessin, avec leurs trous et leurs gravures, sont
  rangées au plus serré sur la plaque selon leurs quantités et les rotations permises ; l'écart et les
  bords sont recontrôlés avant de placer. Jamais essayée sur une vraie machine.
- Menu Fichier : « Nouveau projet » (Ctrl+N), aussi dans la barre du haut.
- Atelier CNC : texte à usiner, en sept polices à trait unique (accents compris) ou dans une police
  du poste, écrit droit, autour d'un cercle ou le long d'un tracé.
- Atelier CNC : boîte à tenons, encoches à l'épaisseur mesurée de la plaque, dessus posé, assemblé
  ou absent ; la découpe avec angles dégagés est proposée dans la foulée.
- Atelier Machines : liens vers le constructeur et la page de la machine, logo au choix.
- Atelier CNC : « Choisir » ouvre une fenêtre avec les machines de l'atelier et les modèles courants.
- Atelier CNC : ponts d'attache sur les découpes (4 mm de large, 2 mm de haut par défaut), placés
  tout seuls ou à la main dans la vue 2D. Un fichier `.mkc` avec ponts demande cette version.
- Atelier CNC : copies de la pièce en colonnes et rangées, « Remplir la plaque », pièce après pièce
  ou parcours après parcours. L'écart vaut le diamètre de la fraise du contour : deux pièces
  voisines partagent la même saignée, coupée en un seul passage. Les ponts d'une copie voisine sont
  épargnés.
- Aide : page Parcours.
- Assistant de parcours : profondeur totale, profondeur de passe et départ réunis en haut de la page,
  avec une vue en coupe du brut, du martyr, de l'outil, des passes et des ponts.
- Assistant de perçage : trou simple ou fraisé. Le diamètre en surface donne la profondeur du cône,
  et deux parcours sont créés, la fraisure puis le perçage.
- Ponts d'attache : nombre par contour au choix, 4 pour commencer, au milieu des côtés. L'espacement
  reste possible.
- Atelier CNC : assistant à la création d'un parcours (contours, outil, profondeurs et vitesses,
  ponts), avec les valeurs conseillées par la banque. Double-clic pour revenir aux réglages.
- Atelier CNC : étape Outils, avec la bibliothèque dans une fenêtre. Les outils retenus sont copiés
  dans le `.mkc` ; si la fiche change, les différences sont montrées et reprises sur demande.
- Atelier CNC : arbre des parcours groupé par outil, à réordonner en glissant ; « Ordre conseillé »
  selon la gamme d'usinage, avec la raison de chaque place.
- Atelier CNC : profondeur de départ sur chaque parcours.
- Atelier CNC : suppression d'un parcours avec confirmation ; Ctrl+Z et Ctrl+Y sur les parcours.
- Atelier Outils : « Fiche PDF » pour un outil du magasin et pour un accessoire, avec le même aperçu
  que la réception (imprimer, enregistrer). Seules les cotes connues de la banque y figurent.
- Modèles `etiquette.typ` et `fiche-accessoire.typ`. Options > Fiches et documents : « Copier les
  modèles livrés » sans toucher aux fichiers présents, « Revenir au modèle d'origine » qui garde la
  version modifiée à côté.
- Aide : pages Fiche outil et étiquette, Accessoires, Stock et achats, Statistiques ; F1 et les
  fenêtres de l'atelier y mènent.
- `cargo xtask paquet` : dossier et zip d'une version, aide compilée comprise. Refuse d'écraser une
  version existante sans `--remplacer`.
- Profil Genmitsu 3018 Pro : pince ER11 de 5 mm.
- Contours et poches : entrée en arc tangent, en hélice ou en rampe, sortie tangente, recouvrement, point de départ au choix. Les arcs restent hors de la pièce et de ses copies.
- Gravure en V : la profondeur suit la largeur des lettres et des motifs, les coins restent vifs ; le milieu des formes larges est vidé ou laissé en relief.
- Chanfrein à la fraise en V, autour d'une pièce ou au bord d'un trou.
- Reprise de matière : une petite fraise ne vide que ce que la grosse a laissé dans une poche.
- Texture : une forme remplie de petits coups de gouge.
- Dégagements d'angle en option des contours et des poches : à 45°, horizontal ou vertical, réglables coin par coin dans la vue, à la taille de l'outil du parcours.
- Nouveau parcours Surfaçage : dresse le dessus du brut, débord et angle des lignes réglables.
- Perçage : débourrage ou brise-copeaux, plongées de plus en plus courtes, pointe débouchante, trous d'un seul diamètre, chemin plus court entre les trous.
- Hauteurs de déplacement et d'approche propres à chaque parcours.
- Pièce 3D : ouvrir ou importer un fichier STEP, affiché dans la vue 3D et gardé dans le projet.
- Dessin : export en DXF, DWG, SVG et PDF (échelle 1 sur A4 ou A3 quand il y tient).

### Modifié

- Atelier CNC : « Nouveau » et « Ouvrir » du ruban demandent s'il faut enregistrer un projet modifié, au lieu
  de l'effacer sans prévenir.
- Atelier Machines : le ruban ne garde que ce qui touche à la machine ; bibliothèque d'outils et
  liste d'achat sont dans l'atelier Outils.
- Vue 3D du pilotage : la broche est un cylindre, dessiné seulement quand la machine est connectée
  (un rectangle blanc restait posé sur l'origine).
- Atelier CNC : l'ordre de la liste est l'ordre d'usinage. Un outil repris plus loin est remonté ;
  les anciens projets sont rangés par outil à l'ouverture, comme ils étaient usinés.
- G-code : les numéros T sont ceux du magasin.
- G-code : les arcs sont écrits en G2 / G3, fichier plus court et avance plus régulière.
- Parcours : passes en profondeur égales (la valeur demandée est un maximum), sens avalant ou opposition, poche vidée en lignes à l'angle voulu, surépaisseur et finitions séparées des flancs et du fond.
- Poche : l'outil passe d'un tour au suivant sans se relever quand il peut y aller tout droit.
- Parcours calculés en tâche de fond : la fenêtre ne se fige plus, l'avancement s'affiche et le calcul peut être arrêté.
- Poche avec îlot : le tour de l'îlot se fait dans le même mode (opposition ou avalant) que le bord.
- Dessin : les options des commandes (Chanfrein, Fermer, Annuler le dernier...) sont en français, à
  l'écran comme au clavier.
- L'étiquette 50 x 25 mm est un PDF avec aperçu et QR code ; elle remplace le fichier SVG.
- Statistiques : avec une machine choisie, le coût par heure de coupe ne s'affiche plus, les achats
  et les casses n'étant pas notés par machine.

### Corrigé

- Dessin : le nouveau nom d'un contour se valide avec Entrée ou par un clic ailleurs. Le champ
  reprenait la main à chaque image et rien ne le validait.
- Dessin : un trait penché devient vertical avec 0 en largeur, horizontal avec 0 en hauteur.
- Atelier CNC : les ponts d'attache sont aussi marqués sur les copies de la pièce. Le G-code les
  contenait déjà.
- G-code à plusieurs outils : après la pause `M0`, l'outil remonte à la hauteur de sécurité avant de
  se déplacer. Si le Z avait été refait sur le brut, il partait en rapide au ras de la pièce.
- G-code : les commentaires trop longs sont coupés sur plusieurs lignes de 70 caractères au plus.
- Gravure en V : les tracés ouverts (texte à trait unique, lignes) étaient ignorés, ils sont suivis à
  la profondeur choisie.
- Dessin : les fichiers DWG s'ouvrent et s'écrivent (le convertisseur n'était pas branché).
- Atelier CNC, étape Machine : les machines de l'atelier sont proposées, plus seulement leur
  catégorie. Sans elles, les pinces et les ponts propres à la machine n'étaient jamais repris.
- Atelier CNC : les zones de bridage sont vérifiées sur tout le trajet de la fraise. Seules les
  extrémités de chaque segment l'étaient : un long passage droit pouvait traverser une bride sans
  alerte.
- Zéro pièce au centre du brut : en fin de programme, la broche partait une demi-profondeur de brut
  trop loin, au risque de taper en butée. Elle s'arrête 10 mm derrière le brut, et l'en-tête du
  G-code indique le bon zéro.
- Émulateur : la broche s'arrête sur M5 et en fin de programme, et la pause M0 d'un changement d'outil
  attend « Reprise », comme sur une vraie carte.
- Statistiques : la dernière tuile n'est plus rognée à droite.

### Amont

- Sparrow v0.3.0 (MIT) et jagua-rs 1.0.0 (MPL-2.0) : moteur d'imbrication, lié tel quel (extension nest).
- SolidCraft v0.51.2 vers v0.61.0 (noyau réorganisé en routeur, sans effet sur l'extension cao ;
  nouveau champ `motion_slot` des lignes du viewport).
- CadCraft v0.20.1 vers v0.21.0. La lecture DXF passe par `craft-dxf` (dépôt storytold/craft-libs),
  le crate `cadcraft-dxf` n'existant plus ; patchs krilla et hayro alignés sur la révision de CadCraft.

*English summary: fifth test release, focused on the CNC workshop: complete toolpaths, G2/G3 arcs, tabs,
grid copies, text, finger-joint boxes, STEP import, drawing exports, and nesting as a test feature.
Arcs, tabs, shared cuts and nesting have not been run on a real machine yet.*

## v0.1.2 bêta 20261206 - 06/12/2026

Quatrième version test, centrée sur l'atelier Outils : assistant de réception, fiches PDF,
nouvelle fiche outil et atelier Accessoires. Notes complètes :
[docs/versions/v0.1.2-beta.20261206.md](docs/versions/v0.1.2-beta.20261206.md).

### Ajouté
- Projets : nouveau format .mkc 2, archive à parties avec sommaire et empreintes
  (`docs/reference/format-mkc.md`). Une partie abîmée est signalée et le projet s'ouvre quand
  même ; une partie inconnue ou plus récente est gardée telle quelle à l'enregistrement ;
  chemins dangereux et archives piégées sont refusés. L'enregistrement passe par un fichier
  temporaire relu avant de remplacer le projet.
- Projets : les anciens .mkc (v0.1.x) s'ouvrent et se convertissent tout seuls. Au premier
  enregistrement, l'original est gardé à côté en `nom.mkc.v1`.
- Projets : option « Garder le G-code dans le projet » (Options, onglet du dessin ; décochée par
  défaut). Le G-code est refait à chaque enregistrement et signalé « périmé » à l'ouverture si les
  parcours, le brut, la machine ou le dessin ont changé depuis (t150).
- Projets : enregistrement automatique toutes les 2 minutes d'un projet modifié, dans
  `%LOCALAPPDATA%\FeBe\MakerCraft\reprise` et, pour un projet déjà enregistré, en `~$nom.mkc` à
  côté de lui. Les copies sont effacées à l'enregistrement et à la fermeture normale ; après un
  plantage, MakerCraft propose de les reprendre au démarrage ou à l'ouverture du projet (t006).
  Avec Nextcloud ou un autre outil de synchronisation, ignorer les fichiers `~*.mkc`.
- Aide : fondations. Touche F1 et menu Aide > « Aide de MakerCraft » ouvrent la rubrique de
  l'écran en cours (atelier et étape) dans le navigateur, depuis le dossier `aide/` livré à côté
  du programme, ou sur le site si ce dossier manque. Le livre (mdBook, `docs/aide`) n'a pour
  l'instant qu'une page d'accueil.
- Outils : nouvelle page Statistiques. On choisit la période (année scolaire, trimestre,
  30 jours, tout, dates) et la machine. Cinq tuiles comparent la période à la même période un an
  plus tôt : temps de coupe, casses, dépense (avec le budget de l'année, modifiable), coût par
  heure de coupe et valeur du stock neuf. Suivent les heures de coupe par mois avec les casses,
  une liste « À surveiller » (outil presque usé, outils sous le seuil, casses répétées, commande
  pas encore reçue), la coupe par outil, les casses par cause et la durée de vie réelle comparée
  à l'estimation (bouton « Ajuster »). « Bilan » enregistre un CSV et une page à imprimer ou à
  enregistrer en PDF depuis le navigateur.
- Machines et Outils : journal de coupe. À la fin de chaque programme (terminé, arrêté ou
  liaison perdue), sa durée de marche, pauses déduites, est notée avec la date et la machine, et
  répartie entre les outils (T du G-code) selon leurs mouvements d'usinage. Le temps s'ajoute à
  l'usure de l'exemplaire en service quand l'outil est au magasin.
- Outils : la fenêtre Casse demande la cause (plongée trop rapide, avance trop forte, pince mal
  serrée, collision avec une bride, matière inadaptée, autre). Le temps de coupe de l'exemplaire
  cassé ou usé est gardé avec le mouvement, pour la durée de vie réelle.
- Assistants : fenêtre standard commune à tous les assistants (crate `assistant-ui`). Colonne des
  étapes à pastilles (les étapes inutiles ne s'affichent pas), consigne, ampoule d'aide avec lien
  vers la page d'aide, illustration à droite, pied Retour / Annuler / Suivant. La fenêtre s'ouvre
  au centre et se déplace ; l'appli est floutée derrière (ou voilée, ou nette : Options).
- Outils : nouvel assistant de réception d'un outil (t172, t175), en six étapes : type d'outil
  (achat ou déjà en stock, IA ou non, forme, référence, photo), préremplissage par IA (requête
  directe si elle est réglée, sinon copier-coller ; lien glissé-déposé), dimensions (champs tirés
  de la table des formes, dessin coté 2D aux codes D1, L1, R1... ou vue en relief), référence et
  achat, montage et stock (pince ER11 préconisée, proposée à la liste d'achat si elle manque),
  vérification avec numéro personnel facultatif et aperçu de la fiche PDF en plein écran.
- Outils : fournisseurs rangés dans la base des achats (repris des noms déjà saisis), avec
  « Ajouter... » en tête de liste. Accessoires : référence, fournisseur, prix, seuil, Ø de pince.
- Fiches PDF : moteur Typst embarqué (crate `fiches`), modèle `fiche-outil.typ` remplaçable,
  QR code, format A4 / A5 / A6, enregistrement automatique à la réception.
- Options : page « Assistants et documents » (onglets Assistants, IA, Fiches et documents). La
  clé du service d'IA est rangée dans le coffre de Windows. Prix TTC par défaut, HT au choix avec
  le taux de TVA.
- Aide : page « Réception d'un outil », avec la table des formes.
- Développement : bac à sable des assistants (`cargo run -p outils-dev --bin bac-a-sable --
  reception`), fausses données, thème clair / sombre, faux émulateur. Jamais livré dans le zip.

### Modifié
- Outils : fenêtre fluide (taille minimale 1280 x 720) ; en-tête, tuiles et onglets de la fiche
  restent en place, seules les zones de contenu défilent. Les commandes de l'outil (Accessible,
  Modifier, Casse, Étiquette) passent à droite du numéro. Casse, Modifier l'outil, Inventaire et
  Modifier l'accessoire s'ouvrent dans la fenêtre standard des assistants, Nouvel accessoire en
  trois étapes (fiche avec image, stock, achat). Atelier Accessoires revu : famille choisie dans
  le ruban, composition à gauche, informations au centre, aperçu à droite, commandes dans le
  ruban seulement. Stock en deux volets réglables (stock 75 %, derniers mouvements dessous).
  Statistiques : période (Tout ; année scolaire, trimestre, 30 jours ; dates du ... au ...),
  machine et bilan dans le ruban seulement. Boutons du ruban de l'atelier en relief.
- Outils : les onglets Activité / Outils / Casses des Statistiques passent tout en bas de la
  fenêtre, à la manière des feuilles d'un classeur Excel.
- Outils : l'ancienne fenêtre de réception est remplacée par le nouvel assistant.
- Outils : nouvelle fiche outil. En-tête, cinq tuiles (stock, usure, coupe, seuil, prix), onglets
  Généralités / Paramètres d'usinage / Historique et grande image à droite (photo de l'outil, sinon
  son dessin coté). La coche « Affichage compact », en bas à gauche, passe à une fiche réduite avec
  vignette et case Élèves dans le titre ; le choix est retenu.
- Outils : atelier Accessoires refait. Familles à gauche, vignettes au centre (image, aperçu d'un
  modèle SolidCraft .sc ou dessin de la pince), détail à droite avec « Utilisé par » (outils qui
  demandent cette pince) et « À la liste d'achat », liste d'achat des accessoires en bas.
- Outils : fiche accessoire avec seuil, Ø de pince, référence, fournisseur choisi dans la base
  (« Ajouter un fournisseur... » en tête), prix, image ou modèle .sc. La page Achats liste aussi
  les accessoires à acheter, avec un bouton « Reçu ».
- Machines : dans l'onglet Fiche du ruban, « Bibliothèque d'outils » et « Liste d'achat » ouvrent
  l'atelier Outils (onglet Outils ou Achats) ; ils restent grisés en mode élève.
- Outils : la case « Accessible aux élèves » quitte le ruban. Elle est dans la fiche de l'outil
  (carte Magasin) et dans une colonne « Élèves » du stock de l'atelier, cochable ligne par ligne,
  en mode prof comme en mode maker. Elle servira à l'atelier Tutorat (t169).

### Corrigé
- Outils : un nom d'outil trop long ne déborde plus sur la barre d'usure et la ligne du dessous
  dans la liste ; il est coupé, et le nom complet s'affiche au survol.
- Outils : dans les statistiques, la valeur des tuiles ne chevauche plus leur titre.

### Retiré
- L'exécutable autonome `makercraft-outils` (bibliothèque d'outils) : tout ce qu'il faisait est
  dans l'atelier Outils de MakerCraft. Son code est archivé hors du dépôt.

*Added: a standard assistant window (movable, blurred background, help bulb) and a six-step
tool reception assistant (shape table, dimensioned drawing, AI pre-fill by copy-paste or direct
request, recommended ER11 collet, PDF tool sheet made with Typst and a QR code); suppliers stored
in the purchase database; new Options page for assistants, AI and documents.*

*Changed: new tool sheet (tiles, tabs, large picture) with a compact variant; Accessories
workshop with families, thumbnails, "used by" and purchase list; Statistics tabs moved to the
bottom like spreadsheet sheets. Removed: the standalone makercraft-outils.exe.*

## v0.1.1 bêta 20261205 - 05/12/2026

Troisième version test, centrée sur la machine et les outils (calibrage, ruban Machines,
atelier Outils). Notes complètes :
[docs/versions/v0.1.1-beta.20261205.md](docs/versions/v0.1.1-beta.20261205.md).

### Ajouté
- Atelier Outils (famille Machines), avec un ruban Accueil, Outils, Accessoires, Magasin, Achats
  et Statistiques. Chaque fraise du magasin reçoit un numéro unique, à utiliser comme T du G-code,
  et une étiquette à imprimer (SVG). L'assistant de réception enregistre un nouvel outil en cinq
  étapes ; il peut préremplir la fiche à partir de la réponse d'une IA, par simple copier-coller
  (l'invite est fournie). On y déclare aussi une casse, on fait l'inventaire, on suit le temps de
  coupe, les accessoires (pinces, écrous, clés...), la liste d'achat, les commandes et leur
  réception, et les dépenses par année scolaire. En mode élève, l'atelier est fermé ; la case « Accessible aux élèves »
  de chaque outil est gardée pour l'atelier Tutorat. Les données vont dans la base personnelle
  (user_tools.db), jamais écrasée.
- Outils : « Importer l'atelier 3018 » remplit le magasin avec les 11 fraises de l'atelier, qui
  gardent leurs numéros 1 à 11 (T du G-code), un exemplaire en service chacune. Le bouton est
  dans l'onglet Accueil et sur la liste vide ; un second import n'ajoute rien.
- Machines : zéro table guidé dans l'onglet Calibrage. Étape 1, X et Y au laser croix (son
  décalage est déduit) ou à la pointe de l'outil ; étape 2, Z à la cale (feuille ou lame du jeu
  de cales). On peut ensuite aller vérifier les trois autres coins (course moins 5 mm de chaque
  côté, remontée à 5 mm au-dessus du martyr entre deux coins).
- Machines : les résultats du calibrage (date, mesure, correction appliquée) sont enregistrés
  dans la fiche de chaque machine. Les badges de la carte Calibrage en découlent, avec le
  détail en info-bulle, et l'onglet Calibrage les liste.
- Machines : avec le zéro table, les déplacements manuels restent sur la table en X et Y (de 0 à
  la course moins 10 mm depuis le zéro, soit 5 mm de marge de chaque côté).

### Modifié
- Machines : le ruban remplace le rail de gauche. Onglets Accueil (machine, connexion,
  programme, commandes ; page Pilotage), Fiche, Calibrage, Réglages Grbl et Entretien ; les
  trois derniers restent masqués en mode élève. Le groupe Machine / Connexion n'est que dans
  l'onglet Accueil. Bibliothèque d'outils et Liste d'achat vont vers l'atelier Outils (grisées
  en attendant) ; Aide et Options sont dans la barre de titre.

### Corrigé
- Machines : la vue 3D / 2D place l'outil et le zéro pièce par rapport au zéro table quand
  c'est lui la référence (elle prenait la position machine brute).
- Machines : le zéro table déduit l'épaisseur de la cale glissée sous l'outil (papier 0,10 ou
  0,08 mm, ou valeur saisie) ; « Refaire le Z » reprend la même cale.
- Machines : l'interrupteur « Corrections appliquées d'office » de la fiche est grisé et
  affiché éteint tant qu'aucune correction (équerrage, planéité) n'est mesurée ; le choix
  enregistré est conservé.

*Changed: the Machines workshop uses ribbon tabs instead of the left rail.*

*Added: guided table zero (laser cross or tool tip, then shim, then corner check) and saved
calibration results with live badges.*

*Fixed: the machine view now follows the table zero; the table zero subtracts the shim
thickness; the calibration corrections switch is disabled until a correction is measured.*

## v0.1.1 bêta 20261128 - 28/11/2026

Deuxième version test, centrée sur le dessin (étape Dessin de l'atelier Fraisage 2,5D). Notes
complètes : [docs/versions/v0.1.1-beta.20261128.md](docs/versions/v0.1.1-beta.20261128.md).

### Ajouté
- Spécification du format de projet `.mkc` version 2 (`docs/reference/format-mkc.md`) :
  archive zip à parties avec manifeste, versions par partie et empreintes, façon `.docx`.
  Pas encore codée.
- Dessin : ruban à groupes façon SolidCraft. La flèche à droite du titre d'un groupe déplie ses
  autres fonctions en mini-ruban ; flèches de défilement aux extrémités quand le ruban déborde.
  Nouvelles commandes : ellipse, polygone, spline, échelle, couper, prolonger, joindre,
  décomposer, chanfrein, réseau (Étoile, Oblong, Grouper, Booléens, Aligner, Répartir grisés).
- Dessin : invites de CadCraft en français (catalogue fr de CadCraft 0.20.1) et noms de
  commandes français dans la ligne de commande.
- Dessin : sélection façon Carbide Create. Rectangle glissé (vers la droite : objets
  entièrement dedans ; vers la gauche : objets touchés), cadre orange à huit poignées et poignée
  de rotation : glisser déplace, met à l'échelle et tourne ; Maj : depuis le centre, rotation
  par pas de 15°. Entrée ouvre la boîte des cotes, à la manière de Galaad.
- Dessin : échelle uniforme ou non, au choix (bouton « Proportions liées » des Propriétés, Ctrl
  l'inverse sur les poignées). Étiré, un cercle devient une ellipse, un arc un arc d'ellipse et
  les arcs des polylignes des segments fins (0,01 mm) ; une seule étape d'annulation.
- Dessin : colonne de droite à un panneau à la fois, onglets en bas : Propriétés (X, Y,
  largeur, hauteur, rayon, rotation, point de référence 3 x 3), 3D, Commentaires (par contour,
  enregistrés dans le `.mkc`).
- Dessin : arbre des contours avec œil (visibilité) et cadenas (verrouillage : plus de
  modification) par contour, barre d'outils (contour courant seul, masquer les autres, tout
  afficher, tout déverrouiller, déplier / replier, nouveau contour), tracés de chaque contour,
  icône « lien » quand des parcours utilisent le contour.
- Dessin : clic droit, menu de la commande en cours ou de la sélection ; clic molette, menu des
  vues (tout voir, cadrer la sélection, zoom).
- Options > Général > Dessin : commandes de CadCraft dans la ligne de commande, origine dans
  la vue 2D, origine dans la vue 3D.
- Barre de titre : numéro de version après MakerCraft, bouton « Mettre à jour » à gauche de
  Machine. La vérification se fait au clic (GitHub, via curl), ou au démarrage si l'option « Vérifier les mises à jour au démarrage » est cochée (non par défaut) ; la fenêtre propose
  Valider (page de téléchargement), Passer cette version, Annuler.
- Fermeture ou ouverture d'un autre projet avec des modifications non enregistrées : fenêtre
  « Enregistrer les modifications ? » (Enregistrer, Ne pas enregistrer, Annuler).
- Barre de titre de Windows : nom du fichier, puis MakerCraft et sa version (aussi dans la barre des tâches) ; logo et nom retirés de la barre d'accès rapide. Aide tout à droite. État de la machine : pastille verte (connectée) ou rouge après l'onglet « Machine » du ruban CNC, un clic ouvre l'atelier Machines, et rappel dans la barre d'état avant les unités (fin du doublon du nom de fichier) ; menu « Extensions » caché par défaut (Options > Général >
  Interface).
- Dessin : variantes au clic droit sur une icône du ruban (cercle : 6, arc : 11, ellipse : 3,
  réseau : rectangulaire, circulaire, le long d'un tracé) ; la dernière utilisée reste affichée et
  se relance d'un clic, retenue d'une séance à l'autre. Chaque variante a son icône (points et éléments qui définissent la forme) ; petit coin sur les boutons à variantes.
- Dessin : réseaux toujours associatifs (lien gardé avec la forme d'origine, modifiables après
  coup, y compris après enregistrement), posés sur le contour de la forme ; décomposer un réseau
  demande confirmation. Réseau rectangulaire créé d'un clic (2 x 2) puis réglé dans Propriétés :
  colonnes, rangées, pas ; réseau circulaire : nombre, angle, rotation des copies ; « Modifier la
  forme d'origine » puis « Terminer » met à jour tous les exemplaires. Le réseau le long d'un
  tracé n'est pas proposé : CadCraft 0.20.1 n'en fait que des copies sans lien. Un réseau choisi seul
  ne montre que ses paramètres.
- Dessin : Étoile (branches, rayons, rotation) et Oblong (longueur hors tout ou entraxe,
  largeur), posés en polylignes fermées ; Point et Points multiples (repères de perçage) ;
  Miroir avec variantes Retourner horizontalement / verticalement (sur place) ; Caler (deux
  paires de points), Étirer, Remplir le brut (mise à l'échelle sans déformer, centrée).
- Contours : renommer sur place (double-clic, F2 ou clic droit ; parcours et commentaires suivent),
  sélectionner ses objets, supprimer un contour et ses objets après confirmation (annulable).
- Contours : couleurs jamais répétées (14 couleurs distinctes, puis teintes réparties).
- Dessin : barre des aides au tracé en bas à gauche de la vue : Accroches (F3, types au clic
  droit), Grille magnétique (F9, pas au clic droit), Ortho (F8), Polaire (F10, pas d'angle au clic
  droit).
- Dessin : édition des nœuds par double-clic sur un objet : ses poignées (sommets, milieux,
  centre) se glissent, avec accroches et aides au tracé ; Échap ou clic dans le vide pour finir.
- Dessin : Polyligne (fermer, ouvrir, joindre...), Diviser, Jalonner, Allonger, Inverser le sens,
  Raccord lisse, Doublons ; groupe Aides : lignes de construction et cotes sur leurs contours
  Construction et Cotes (jamais usinés, contour courant rétabli ensuite), Mesurer (distance,
  aire) avec le résultat sous la vue.
- Dessin : calculs dans les valeurs saisies (W/2+5, @(10+5)*2,0 ; W et H : largeur et hauteur
  du brut) ; accroches sur les coins, milieux des bords et centre du brut.
- Dessin : clic droit sur la sélection > Envoyer dans le contour (changer les objets de contour).
- Dessin : menu d'un sommet en édition des nœuds (supprimer, segment en arc ou en droite,
  ajouter un sommet au milieu) ; longueur et angle affichés près du curseur ; Contraintes
  (automatiques, géométriques, cotes pilotantes) ; Réparer (fermer les tracés presque fermés,
  joindre) ; Dégagements dogbone et T-bone au rayon de la fraise.
- Ruban : le petit ruban des autres fonctions d'un groupe reste dans la fenêtre et défile avec
  des chevrons quand il est trop large.
- Dessin : Historique de construction dans la colonne de droite (clic sur une étape : revenir
  juste après ; caché à la prochaine action) ; points de construction (contour Construction) ;
  croix bleue au point qui sera pris par la grille, l'ortho ou le polaire.
- Dessin : Importer ouvre au clic la liste des formats (DXF / DWG ; c2d, gal, SVG, STEP grisés,
  à venir).
- Dessin : un clic remplace la sélection (Maj ajoute ou retire), Ctrl+Z / Ctrl+Y annulent et
  rétablissent, chevrons étroits aux extrémités du ruban.

### Amont
- SolidCraft v0.41.0 -> v0.51.2 (extension `cao`) : import STEP plus robuste, import IGES,
  mises en plan, assemblages, tôlerie. Aucun changement de notre code, sauf le numéro de version.
- CadCraft reste en v0.20.1 : pas de nouvelle release stable depuis le 11/11/2026.

*English: drawing step reworked (grouped ribbon with fold-out groups, French prompts, new
commands, Carbide-style selection frame with move / scale / rotate grips, Galaad-style
dimension box, right column with Properties / 3D / Comments tabs, contour tree with visibility
and lock, context menus, drawing options); on-demand update check; SolidCraft upgraded to
v0.51.2; CadCraft stays on v0.20.1 (no newer stable release).*

### Corrigé
- Dessin : les commandes du ruban lancées sur une sélection (réseau circulaire, déplacer,
  tourner, miroir...) repartaient sans objet et redemandaient la sélection.
- Dessin : dégagements dogbone et T-bone. Le tracé suit désormais l'encoche que laisse la fraise
  qui touche le coin (sur la bissectrice, ou dans la paroi du segment qui part pour le T-bone),
  au lieu d'une boucle extérieure rattachée au coin par un seul point.
- Dessin : à la fin d'un réseau circulaire, le nouveau réseau est choisi et ses paramètres
  s'affichent dans Propriétés (comme pour le réseau rectangulaire).
- Mises à jour : seule une version plus récente est proposée (une version plus ancienne
  publiée sur GitHub était annoncée comme nouvelle).

### Problèmes connus
- Réseau circulaire : à sa création, Propriétés n'affiche pas encore ses paramètres.
- Quelques invites de CadCraft encore en anglais ; panneau Propriétés qui déborde un peu à droite.

## v0.1.0 bêta 20261121 - 21/11/2026

Première version test publique, pour Windows 10 / 11 (64 bits). Notes complètes :
[docs/versions/v0.1.0-beta.20261121.md](docs/versions/v0.1.0-beta.20261121.md).

### Ajouté
- **Application de bureau** à ateliers (egui 0.37) : sélecteur « Ateliers » en haut à gauche,
  ruban, barre d'accès rapide, thème sombre, Options avec le choix du mode maker / prof / élève.
- **Atelier CNC - Fraisage 2,5D** en six étapes (Machine, Brut, Dessin, Parcours, Simulation,
  Usinage) :
  - dessin avec le moteur de CadCraft, import DXF / DWG, un calque = un contour ;
  - parcours contour extérieur ou intérieur, sur le trait, poche, perçage, gravure, vitesses
    proposées par la banque d'outils ;
  - G-code Grbl avec rappel de l'outil et de la pince ER11 avant chaque pause M0, dégagement de
    fin de programme (pièce ou G53) ;
  - projets `.mkc` (dessin CadCraft, modèle SolidCraft et données MakerCraft dans une archive).
- **Atelier Machines** : Fiche (machine, équipements, état du calibrage), Pilotage (positions
  pièce et table, zéro par axe, déplacement manuel, broche, arrêt logiciel, vue 3D / 2D, console,
  envoi d'un programme), rail de gauche, machine, port et connexion dans le ruban ; double
  validation des déplacements longs sans zéro valable.
- **Pilotage Grbl 1.1 / grblHAL** (extension `machine`) : transports série, TCP et émulateur
  intégré ; erreurs et alarmes expliquées en français (cause, quoi faire).
- **Banque d'outils** (extension `tooldb`, exe autonome `makercraft-outils`) : profil Genmitsu
  3018-PRO, 11 outils d'atelier numérotés avec leur pince, valeurs de coupe OSB, MDF,
  contreplaqué, mousse, acrylique.
- **Carbide Create** : lecture des projets `.c2d` (extension `c2d`), appli glisser-déposer
  `c2d_to_nc` et outil en ligne de commande `makercraft-c2d`.
- **Outils en ligne de commande** : `makercraft-cli` (commandes des extensions),
  `makercraft-send` (console et envoi de G-code).
- **À propos** selon la règle FeBe : 7 onglets (Le logiciel, L'Auteur, Droits d'auteur, RGPD,
  Sources, Mises à jour avec les versions des sources, Contact).
- **Dépôt public** : README bilingue, captures, modèles d'issues, Discussions GitHub avec
  formulaires en français et en anglais, page Patreon.

### Amont
- Greffe de **CadCraft v0.20.1** (extension `dao`) et de **SolidCraft v0.41.0** (extension `cao`),
  en dépendances git épinglées, sans modifier leurs sources.
- Portages GPL suivis dans `upstream.toml` : LaserGRBL 7.14.1, Candle, Universal G-Code Sender
  2.1.27 ; projets de référence en lecture seule (bCNC, OpenBuilds CONTROL, COPO, craft-launcher,
  Cut-Craft, cavalier_contours, grblHAL, gSender, svg2gcode).
- Fiche de référence Carbide Create V8 (analyse boîte noire, interopérabilité) et abaque des
  paramètres de coupe dans `docs/reference/`.

### Fondations (18/10 au 13/11/2026)
- Workspace Rust : noyau `geom` et `ext-api` (contrat d'extension, registre de commandes),
  `xtask ci` et `xtask upstream`, suivi des projets amont.

*English: first public test release. Desktop app with workshops: CNC 2.5D milling (CadCraft
drawing engine, DXF/DWG import, profile, pocket, drilling and engraving toolpaths, Grbl G-code,
.mkc projects) and Machines (machine sheet, jog, spindle, software stop, program sending,
built-in emulator, Grbl alarms explained in French). Standalone tool library, Carbide Create
.c2d reader and c2d_to_nc, command-line tools, classroom mode preview (teacher / pupil).*
