<p align="center"><img src="images/icone.png" alt="MakerCraft" width="112"></p>

<h1 align="center">MakerCraft</h1>

<p align="center">
  <b>Du dessin à la pièce usinée, dans un seul logiciel libre.</b><br>
  <i>From drawing to machined part, in one free and open-source program. <a href="README.en.md">Read this page in English</a></i>
</p>

<p align="center">
  <a href="https://github.com/FeBeSoft/makercraft/releases/tag/v0.4.1-beta.20261225"><img src="https://img.shields.io/badge/version-0.4.1%20b%C3%AAta%2020261225-orange" alt="Version 0.4.1 bêta 20261225"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%2064%20bits-blue" alt="Windows 10 / 11, 64 bits">
  <img src="https://img.shields.io/badge/Rust-egui-blue" alt="Rust / egui">
  <img src="https://img.shields.io/badge/licence-GPL--3.0-green" alt="GPL-3.0">
</p>

<p align="center"><img src="images/cnc-parcours.png" alt="Atelier CNC, parcours de plaquettes sur une plaque" width="900"></p>

MakerCraft prépare et pilote le fraisage sur les petites fraiseuses. On dessine ou on importe, on crée les parcours avec un assistant, on simule, puis on lance la machine. Il s'adresse aux makers et aux classes de technologie. L'interface est en français ou en anglais.

**[Télécharger la bêta 0.4.1](https://github.com/FeBeSoft/makercraft/releases/tag/v0.4.1-beta.20261225)** | [Site](https://makercraft.fe-be.fr) | [Aide](https://makercraft.fe-be.fr/aide/) | [Notes de version](docs/versions/v0.4.1-beta.20261225.md) | [Historique](CHANGELOG.md) | [Discussions](https://github.com/FeBeSoft/makercraft/discussions)

> Le logiciel est **fonctionnel de bout en bout**, du dessin au pilotage de la machine. Il reste en bêta jusqu'à la 1.0.0, le temps d'essayer chaque fonction sur de vraies machines : la [liste de ce qui est en cours de test](#en-cours-de-test-sur-machine-réelle) est plus bas. Commencez par l'émulateur intégré, puis par une chute.

## Ce que fait la 0.4.1

Les nouveautés : des pièces de plusieurs projets sur une même plaque, les mêmes étapes dans tous les assistants de parcours, une simulation 3D plus nette avec un chronomètre, la vraie table de la 3018 et vos gestes de souris dans les vues 3D.

| Famille | Dans cette version |
|---|---|
| **Dessin** | Ligne, polyligne, cercle, arc, ellipse, spline, polygone, étoile, oblong, rectangle arrondi ou chanfreiné ; cotes, contraintes, accroches, réseaux ; polices de gravure et pochoirs, texte différent par copie ; boîte à tenons, incrustation, touche de guitare |
| **Parcours** | Contours, détourage, poche, gravure, gravure en V, chanfrein, texture, surfaçage ; reprise de matière, entrées en arc, en hélice ou en rampe ; ponts d'attache posés d'office ; contours choisis d'un clic sur l'aperçu |
| **Relief et pièces 3D** | Relief tiré de formes, d'une image ou d'une pièce 3D ; tour, poches, trous et chanfreins reconnus dans un STEP, un STL ou un modèle SolidCraft |
| **Perçage** | Simple, fraisé, chanfreiné, lamé, étagé, profond, fileté à la fraise, alésage, pointage, trou de serrure |
| **Tenir la pièce** | Brides, vis, zones interdites, plusieurs montages, retournement ; hauteur du brut contrôlée en plusieurs points |
| **Plusieurs pièces** | Grille de copies, plaque remplie, coupe commune, pièces de plusieurs projets ; imbrication au plus serré **en test** |
| **Simulation et coût** | Matière enlevée en 2D et 3D, rejeu bloc par bloc, vues en coupe, chronomètre, alertes ; durée et prix de revient |
| **Avant l'envoi** | Programme comparé à la machine, au brut et aux brides ; passage à vide, liste à cocher |
| **Machines** | Grbl 1.1 et grblHAL par USB, arrêt en deux temps, changement d'outil avec reprise du Z ; Isel à carte IMC4, émulateur ; calibrage guidé, sonde, caméra, réglages `$$` et alarmes expliqués, entretien et journal |
| **Langue et unités** | Français, anglais, ou une autre langue avec un fichier ; millimètres ou pouces, prix dans votre monnaie |
| **Outils** | Magasin numéroté, vitesse maxi par fraise, réception assistée, usure, casses, achats, accessoires, bibliothèques Fusion et Vectric |
| **En classe** | Mode élève protégé par un mot de passe, remise des travaux, file de passage, rangement dans le Nuage |

**Fichiers ouverts** : `.mkc`, DXF, DWG, SVG, `.c2d` (Carbide Create), STEP, STL, `.sc` (SolidCraft), G-code, et les images en fond ou en relief.
**Fichiers écrits** : `.mkc`, G-code Grbl, ISO réglable, NCP Isel, `.iso` pour GPilote, DXF, DWG, SVG, PDF, STL (relief).

Les fichiers `.cao`, `.fao` et `.pcb` des Charly Robot passent par l'[Interface Charly](https://github.com/FeBeSoft/charly-interface), un programme séparé et facultatif.

## Les neuf étapes d'une pièce

Machine, Brut, Dessin, Outils, Parcours, Imbrication, Coût, Simulation, Usinage. Chaque étape a son onglet et affiche le début de son aide.

<p align="center">
  <img src="images/cnc-trou-fraise.png" alt="Assistant de perçage : trou fraisé, vue en coupe" width="440">
  <img src="images/cnc-ponts.png" alt="Assistant de contour : ponts d'attache" width="440">
</p>

## En cours de test sur machine réelle

Ces fonctions marchent dans le logiciel et sur l'émulateur, mais n'ont encore usiné aucune pièce : les arcs, les ponts, la fraisure, le lamage, le filetage, le trou de serrure, la gravure en V des tracés ouverts, la coupe commune, l'imbrication, les pièces de plusieurs projets et tout ce qui est arrivé avec la 0.3.0. L'envoi Grbl refait dans la 0.4.0 et le G-code en pouces n'ont tourné que sur l'émulateur. Soyez prudent avec le changement d'outil, le palpage, le calibrage, la correction d'équerrage et de pente, la reprise d'un programme et le pilotage de l'Isel : elles déplacent la machine. Sur un projet neuf pour la 3018, le martyr est posé d'office : décochez-le si votre table est nue.

Vous avez essayé ? [Racontez-le dans les Discussions](https://github.com/FeBeSoft/makercraft/discussions).

## Installation

1. Téléchargez le zip sur la [page de la version](https://github.com/FeBeSoft/makercraft/releases/tag/v0.4.1-beta.20261225) et décompressez-le où vous voulez.
2. Lancez `makercraft.exe`. L'exécutable n'est pas encore signé (certificat en cours de vérification chez Certum) : si SmartScreen s'affiche, choisissez « Informations complémentaires », puis « Exécuter quand même ».
3. Ouvrez `exemple-porte-cles.mkc` et connectez l'émulateur.

Pour une 3018 en USB, si Windows ne reconnaît pas le port, installez le [pilote CH340](https://www.wch-ic.com/downloads/CH341SER_EXE.html), sur le site du fabricant (page en anglais).

Les réglages sont dans `%APPDATA%\FeBe\MakerCraft`. MakerCraft ne se connecte à Internet que si vous le demandez.

## La suite

La bêta continue jusqu'à la 1.0.0. Viennent ensuite une revue de l'aspect général et de nouvelles fonctions de dessin. Gravure d'images, laser et circuits imprimés sont prévus plus tard.

L'import des fichiers Galaad se prépare aussi. Si vous en avez gardé, quelques exemples à [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr) aideraient beaucoup.

## Participer

Une question ou une idée va dans les [Discussions](https://github.com/FeBeSoft/makercraft/discussions), un bug dans les [issues](https://github.com/FeBeSoft/makercraft/issues/new/choose). Vous pouvez aussi écrire à [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr), en joignant ce que donne « Copier les informations de version » dans la fenêtre À propos. Une étoile sur le dépôt aide d'autres profs et makers à le trouver.

## English summary

**[Full page in English](README.en.md)**

MakerCraft is a free (GPL-3.0) Windows program for CNC milling on small machines: 2D drawing, toolpath wizards, drilling, relief carving, features recognised in STEP and STL parts, copies on a sheet, material removal simulation, part cost, machine control and tool stock. It drives Grbl, grblHAL and Isel IMC4 controllers, and checks the program against the machine, stock and clamps before writing it. A classroom mode is protected by a password. It opens DXF, DWG, SVG, Carbide Create, STEP and STL files. The interface, the help and the PDF sheets are in English or French, in millimetres or inches. It works from end to end and stays in beta until 1.0.0: the reworked Grbl sender has only run on the emulator, so start there, then do a dry run, then scrap material. The program is not signed yet, code signing is under way with Certum. If Windows does not see a 3018 on USB, install the [CH340 driver](https://www.wch-ic.com/downloads/CH341SER_EXE.html).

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
- Auteur / Author : FIRRE Emmanuel (FeBe, [@FeBeSoft](https://github.com/FeBeSoft))
- Contact : [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr)
- Soutien / Support : [Patreon FeBeSoft](https://www.patreon.com/c/FeBeSoft) (le logiciel est et restera gratuit / the software is and will remain free)

Licence : GPL-3.0-or-later (voir [`LICENSE`](LICENSE)). Les composants MIT / Apache intégrés gardent leur licence.

---

<p align="center">Un projet <a href="https://fe-be.fr">FeBe</a> - logiciels libres pour makers</p>
