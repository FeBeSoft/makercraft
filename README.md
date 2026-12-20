<p align="center">
  <img src="images/icone.png" alt="MakerCraft" width="128">
</p>

<h1 align="center">MakerCraft</h1>

<p align="center">
  <b>Atelier 2D/3D pour makers et classes de technologie : CNC, laser, PCB et pilotage de machines.</b><br>
  <i>2D/3D workbench for makers and technology classes: CNC, laser, PCB and machine control.</i>
</p>

<p align="center">
  Si MakerCraft vous sert, une étoile ⭐ en haut de la page aide d'autres profs et makers à le trouver.<br>
  <i>If MakerCraft is useful to you, a star ⭐ at the top of the page helps other teachers and makers find it.</i>
</p>

<p align="center">
  <a href="https://github.com/FeBeSoft/makercraft/releases/tag/v0.2.1-beta.20261220"><img src="https://img.shields.io/badge/version-0.2.1%20b%C3%AAta%2020261220-orange" alt="Version 0.2.1 bêta 20261220"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%2064%20bits-blue" alt="Windows 10 / 11 64 bits">
  <img src="https://img.shields.io/badge/Rust-egui-blue" alt="Rust / egui">
  <img src="https://img.shields.io/badge/licence-GPL--3.0-green" alt="GPL-3.0">
</p>

<p align="center">
  <img src="images/cnc-parcours.png" alt="MakerCraft - atelier CNC, parcours d'usinage" width="900">
</p>

## Version test / Test release : v0.2.1 bêta 20261220

**[Télécharger la version test](https://github.com/FeBeSoft/makercraft/releases/tag/v0.2.1-beta.20261220)** (Windows 10 / 11, 64 bits). Nouveautés : [notes de version](docs/versions/v0.2.1-beta.20261220.md) ; historique complet : [CHANGELOG](CHANGELOG.md).

**Nouveau dans la bêta du 20/12** : la simulation d'enlèvement de matière avec vue en coupe, la fiche de gamme et le gabarit papier, le brut placé sur la table, les perçages complets (lamage, filetage à la fraise), l'import SVG et Carbide Create, une image de fond à décalquer, les réglages Grbl expliqués, l'entretien et le journal de la machine.

*New in the 20 December beta: material removal simulation with a section view, setup sheet and paper template, stock placed on the table, counterbores and thread milling, SVG and Carbide Create import, background image tracing, Grbl settings explained, machine maintenance log.*

C'est une **préversion** : tout n'est pas fini, et elle sert surtout à recueillir vos avis. Essayez-la d'abord **avec l'émulateur intégré**, sans machine réelle. Ne l'utilisez pas encore pour un travail qui compte.

*This is a **pre-release** for feedback. Try it first **with the built-in emulator**, without a real machine, and do not rely on it for real work yet.*

**Nouveau dans la 0.2.0 bêta** : un assistant pour chaque parcours avec une vue en coupe des profondeurs, les trous fraisés, les ponts d'attache, la gravure en V, le chanfrein, la texture et le surfaçage, le texte à usiner et les boîtes à tenons, plusieurs copies sur la plaque, l'ouverture des fichiers STEP, et une première imbrication **en test**. Les arcs, les ponts, la fraisure et l'imbrication n'ont pas encore servi sur une vraie machine : commencez par l'émulateur, puis par une chute.

*New in 0.2.0 beta: a wizard for each toolpath with a section view of the depths, countersunk holes, tabs, V-carving, chamfer, texture and facing, text and finger-joint boxes, copies on the sheet, STEP files, and a first nesting feature (test). Arcs, tabs, countersinks and nesting have not run on a real machine yet.*

<p align="center">
  <img src="images/cnc-trou-fraise.png" alt="Assistant de perçage : trou fraisé, vue en coupe" width="290">
  <img src="images/cnc-ponts.png" alt="Assistant de contour : ponts d'attache" width="290">
  <img src="images/cnc-gravure-v.png" alt="Assistant de gravure en V" width="290">
</p>

MakerCraft réunit dans une seule application des **ateliers** que l'on choisit d'un clic, comme les espaces de travail des logiciels de CAO : CNC, laser, PCB et pilotage des machines. Chaque atelier pourra aussi fonctionner seul. Le logiciel est **libre (GPL-3.0) et gratuit**, et le restera.

<p align="center">
  <img src="images/atelier.png" alt="Choix de l'atelier" width="700">
</p>

## Ce qui fonctionne déjà

### Atelier CNC - Fraisage 2,5D

Sept étapes, dans l'ordre de fabrication, une par onglet du ruban :

- **Machine** : la machine de la banque (Genmitsu 3018-PRO pour l'instant), ses courses.
- **Brut** : dimensions, matière, zéro pièce, zones de bridage interdites à l'outil.
- **Dessin** : le moteur de dessin de CadCraft, avec un ruban à groupes et des variantes au clic droit (cercles, arcs, ellipses, polygone, étoile, oblong, points de perçage...), une sélection à poignées façon Carbide Create (déplacer, mettre à l'échelle, tourner), la boîte des cotes façon Galaad (Entrée), les Propriétés, des réseaux qui restent liés à leur forme d'origine, l'édition des nœuds, les dégagements dogbone et T-bone, les aides au tracé (accroches, grille, ortho, polaire, calculs comme `W/2+5`), les lignes de construction et les cotes. Import DXF / DWG. Un calque = un contour à usiner, dans un arbre avec visibilité, verrou et commentaires.
- **Outils** : les outils retenus pour la pièce, copiés dans le projet.
- **Parcours** : contour extérieur ou intérieur, sur le trait, poche, reprise, perçage, gravure, gravure en V, chanfrein, texture et surfaçage, créés par un assistant qui propose outil et vitesses et montre les profondeurs en coupe. Trou simple ou fraisé. Ponts d'attache en nombre réglable, copies sur la plaque, ordre à la souris ou conseillé selon la gamme. Imbrication des pièces, **en test**.
- **Simulation** : contrôle des passages dans les brides, de la profondeur et de la durée.
- **Usinage** : écriture du G-code Grbl, avec le rappel de l'outil et de la pince ER11 à chaque changement d'outil, et envoi direct vers l'atelier Machines.

Les projets sont enregistrés en `.mkc` (format 2 depuis la v0.1.2 : les anciens projets s'ouvrent et se convertissent tout seuls), avec un enregistrement automatique toutes les 2 minutes et une reprise proposée après un plantage. Un exemple est fourni : `exemple-porte-cles.mkc`.

<p align="center">
  <img src="images/cnc-dessin.png" alt="Atelier CNC - dessin" width="440">
  <img src="images/cnc-usinage.png" alt="Atelier CNC - G-code" width="440">
</p>

### Atelier Machines

- **Fiche** : la machine, sa mécanique, sa broche, ses pinces, et les équipements installés (arrêt d'urgence, fins de course, sonde, laser croix, caméra...). Les commandes s'activent selon ce qui est coché.
- **Calibrage** : zéro table guidé (X et Y au laser croix, Z à la cale, vérification aux coins), résultats enregistrés dans la fiche de la machine avec leurs badges. Avec le zéro table, les déplacements manuels restent sur la table.
- **Pilotage** : position pièce et table, zéro par axe, déplacement manuel à la souris ou au clavier, broche, arrêt logiciel, vue 3D / 2D, envoi d'un programme, console Grbl.
- Grbl 1.1 / grblHAL par port USB, ou par l'**émulateur intégré** (choisi par défaut).
- Alarmes et erreurs Grbl **expliquées en français**, avec la cause probable et quoi faire.
- Sur une vraie machine sans zéro valable, les déplacements longs demandent une ou deux validations.

<p align="center">
  <img src="images/machines-fiche.png" alt="Atelier Machines - fiche" width="440">
  <img src="images/machines-pilotage.png" alt="Atelier Machines - pilotage" width="440">
</p>

### Atelier Outils

- **Magasin** : chaque fraise a sa fiche (stock, usure, coupe, seuil, prix en tuiles ; onglets Généralités, Paramètres d'usinage et Historique ; image de l'outil), un numéro qui sert de T dans le G-code et une étiquette à imprimer. Un affichage compact existe pour les petits écrans.
- **Réception d'un outil** : un assistant guide l'achat ou l'entrée d'un outil déjà en stock, avec un préremplissage par l'IA de votre choix (facultatif), les cotes selon la forme avec un dessin qui les repère, le fournisseur et la pince ER11 préconisée. Il se termine par une fiche PDF avec QR code (A4, A5 ou A6).
- **Accessoires** : pinces, écrous, brides... avec leur stock et les outils auxquels ils se relient.
- **Stock et achats** : mouvements, seuils, liste d'achat, fournisseurs.
- **Statistiques** : temps de coupe noté à chaque programme, casses et leur cause, dépense et budget de l'année, durée de vie réelle des outils, bilan en CSV ou à imprimer.

Tous les assistants partagent la même fenêtre : les étapes à gauche, la consigne au centre, une illustration à droite et une ampoule pour l'aide (F1 ouvre la rubrique de l'écran en cours).

## En cours

- **Machines** : équerrage et planéité du martyr, réglages Grbl (lecture, explication, sauvegarde), entretien et journal, caméra, palpage.
- **CNC** : assistants de parcours plus détaillés, simulation de l'enlèvement de matière, fonctions de dessin de Carbide Create.
- **Outils** : catalogue en ligne, webcam pour la photo des outils.

## Prévu

- **v0.2** : la Genmitsu 3018-PRO pleinement utilisable, avec au moins les fonctions de Carbide Create.
- **v0.3** : la fraiseuse Isel CPM 2018.
- Ensuite : usinage 3D, gravure d'images, laser, circuits imprimés (PCB).
- L'import des dessins de la suite Galaad est envisagé, pour les ateliers de technologie qui en ont encore.

## Un logiciel, deux usages

Le mode se choisit dans **Options > Général**.

- **Maker** : seul à l'atelier ou au fablab, tout est accessible.
- **En classe (prof / élève)** : le prof garde la main sur les réglages et la machine, l'élève prépare et lance son travail dans un cadre sûr. En mode élève, la fiche machine est en lecture seule, les réglages sont masqués, les pas et la vitesse de déplacement sont limités, la broche, le déverrouillage, la console et le lancement d'un programme sont réservés au prof.

**Échanges avec les élèves par le Nuage du prof** (prévu) : l'élève dépose son projet `.mkc` par un simple lien de dépôt, sans compte, dans le Nuage apps.education du prof (WebDAV) ; le prof le retrouve dans MakerCraft, dans une file d'attente avec la durée de chaque usinage. Aussi prévus : passage en mode prof par mot de passe, option « maker seulement », validation du prof avant usinage, modèles de projets prêts à l'emploi.

> **Aperçu** : dans cette version, le mode élève n'est pas protégé par un mot de passe (un élève peut repasser en mode maker) et ne remplace jamais la surveillance de l'enseignant. Il est là pour recueillir vos avis.

## Donnez votre avis

Chaque retour compte, même court : une capture et deux lignes suffisent. Les idées des utilisateurs décident de ce qui arrive dans la v0.2.

- **Par courriel** : [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr) (avec les informations de version : À propos > « Copier les informations de version »).
- **Sur GitHub** : une question ou une idée dans les [Discussions](https://github.com/FeBeSoft/makercraft/discussions) ([Questions et entraide](https://github.com/FeBeSoft/makercraft/discussions/categories/questions-et-entraide), [Suggestions](https://github.com/FeBeSoft/makercraft/discussions/categories/suggestions)...), un bug précis dans les [issues](https://github.com/FeBeSoft/makercraft/issues/new/choose).
- **Pour suivre le projet** : [Facebook FeBeSoft](https://www.facebook.com/FeBeSoft) et [Patreon FeBeSoft](https://www.patreon.com/c/FeBeSoft).

À essayer en priorité :

1. L'installation et le premier lancement.
2. Ouvrir `exemple-porte-cles.mkc`, ou importer un DXF, créer des parcours et écrire le G-code.
3. Se connecter à l'émulateur et jouer le programme.
4. Avec une machine Grbl : seulement **lire** son état au début, sans usiner. Décrivez-la dans [Machines](https://github.com/FeBeSoft/makercraft/discussions/categories/machines) (modèle, courses, broche, pinces) pour enrichir la banque de machines.
5. Vos outils et leurs conditions de coupe dans [Outils](https://github.com/FeBeSoft/makercraft/discussions/categories/outils).
6. Enseignants : votre avis sur le mode élève et sur l'échange par le Nuage, dans [En classe](https://github.com/FeBeSoft/makercraft/discussions/categories/en-classe).
7. Ce qui est clair, ce qui ne l'est pas, ce qui manque par rapport à Carbide Create ou à vos logiciels habituels.

## Installation

1. Téléchargez `MakerCraft-v0.2.0-beta.20261213-windows-x64.zip` depuis la [page de la version](https://github.com/FeBeSoft/makercraft/releases/tag/v0.2.0-beta.20261213) et décompressez-le où vous voulez.
2. Lancez `makercraft.exe`. L'exécutable n'est pas encore signé : Windows SmartScreen peut afficher un avertissement ; cliquez sur « Informations complémentaires », puis « Exécuter quand même ».
3. Pour une 3018 en USB, installez le pilote CH340 si Windows ne reconnaît pas le port.

Rien n'est installé ailleurs : les réglages sont dans `%APPDATA%\FeBe\MakerCraft`. MakerCraft ne fait **aucune connexion réseau** de lui-même : seul le bouton « Mettre à jour », quand on clique dessus, demande à GitHub la dernière version publiée (et au démarrage si l'option, non cochée par défaut, est activée).

## English summary

MakerCraft is a free (GPL-3.0) workbench for makers and technology classes. This **test release** (Windows 10/11, 64-bit) includes the CNC 2.5D milling workshop (drawing, DXF/DWG import, toolpaths, checks, Grbl G-code), the Machines workshop (machine sheet, guided table zero, jog, spindle, program sending, emulator, Grbl alarms explained) and the Tools workshop (cutter stock with tool sheets and labels, a reception wizard with optional AI pre-fill and a printable PDF sheet with a QR code, accessories, purchases, cutting time and breakage statistics). A classroom mode (teacher / pupil) is available as a preview, without password yet. The interface is in French for now. Feedback is very welcome: questions in [Q&A](https://github.com/FeBeSoft/makercraft/discussions/categories/q-a), your machine in [Machine Profiles](https://github.com/FeBeSoft/makercraft/discussions/categories/machine-profiles), your cutting tools in [Tools](https://github.com/FeBeSoft/makercraft/discussions/categories/tools), bugs in the [issues](https://github.com/FeBeSoft/makercraft/issues/new/choose), or by email at [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr).

## Développement / Development

Prérequis : Rust ≥ 1.95 (MSVC sous Windows), Git.

```
cargo build --release -p makercraft   # -> target\release\
cargo test
cargo xtask ci          # fmt + clippy + tests, avant chaque commit
cargo xtask paquet      # dossier et zip de la version, aide comprise (après la compilation release ; demande mdbook)
```

```
crates/core/   noyau sans métier : geom, ext-api (contrat d'extension, commandes, hôte)
crates/ext/    extensions : machine, c2d, cam, dao (CadCraft), cao (SolidCraft), mkc (projet), tooldb
apps/          makercraft (application), c2d_to_nc, outils-dev (bac à sable, hors zip),
               makercraft-send (console et envoi de G-code), makercraft-cli, makercraft-c2d
banque/        banque d'outils, de matériaux et de machines (TOML, compilée en SQLite)
```

Règles : jamais de `unwrap` / `expect` hors tests, pas d'`unsafe` ; tout est une commande `extension.action` ; le noyau ne dépend d'aucune extension ; le code amont n'est jamais modifié. Détails : [`docs/architecture.md`](docs/architecture.md), projets amont : [`UPSTREAM.md`](UPSTREAM.md).

Interopérabilité : MakerCraft lit les fichiers d'autres logiciels dans le respect de l'article L122-6-1 du Code de la propriété intellectuelle, sans copie de leur code ni contournement de protection. Projet indépendant, non affilié à ArtCraft / Storyteller, aux auteurs de SolidCraft ni à Carbide 3D.

## Remerciements / Credits

- [CadCraft](https://github.com/storytold/cadcraft) et [SolidCraft](https://github.com/tangency-labs/solidcraft), dont MakerCraft utilise le moteur de dessin, la lecture DXF et le noyau 3D
- [LaserGRBL](https://github.com/arkypita/LaserGRBL), [Candle](https://github.com/Denvi/Candle) et [Universal G-Code Sender](https://github.com/winder/Universal-G-Code-Sender), dont le pilotage des machines Grbl s'inspire
- [Grbl](https://github.com/gnea/grbl) et [grblHAL](https://github.com/grblHAL)
- Emil Ernerfeldt et les contributeurs d'[egui / eframe](https://github.com/emilk/egui)
- les concepteurs de la suite Galaad, qui a équipé tant d'ateliers de technologie
- [Sparrow](https://github.com/JeroenGar/sparrow) et [jagua-rs](https://github.com/JeroenGar/jagua-rs), de Jeroen Gardeyn, pour le calcul de l'imbrication
- les équipes de Rust, serde, rusqlite, geo et boostvoronoi
- A. V. Hershey (National Bureau of Standards) et James Hurt pour les polices Hershey, Windell H. Oskay (Evil Mad Scientist) pour les polices EMS, Ellen Wasbo pour les versions lissées, les auteurs de Relief SingleLine : polices à trait unique, licences dans `crates/ext/dao/fonts/`
- COPO (gbulleryahen-hash, GPL-3.0) pour le regroupement de ces polices et l'idée de la boîte à tenons

## Liens / Links

- Site : [makercraft.fe-be.fr](https://makercraft.fe-be.fr)
- Contact : [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr)
- Soutien / Support : [Patreon FeBeSoft](https://www.patreon.com/c/FeBeSoft) (le logiciel est et restera gratuit / the software is and will remain free)

Licence : GPL-3.0-or-later (voir [`LICENSE`](LICENSE)). Les composants MIT / Apache intégrés gardent leur licence.

---

<p align="center">Un projet <a href="https://fe-be.fr">FeBe</a> - logiciels libres pour makers</p>
