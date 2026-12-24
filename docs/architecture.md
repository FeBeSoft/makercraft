# Architecture de MakerCraft

## Couches

| Couche | Crate | Rôle | État |
|---|---|---|---|
| L0 | `core/geom` | vecteurs 2D/3D, boîtes englobantes (unifiés plus tard avec cadcraft/solidcraft-geom) | ✅ base |
| L0 | `core/langue`, `core/langue-macros`, `core/langue-modele` | textes de l'interface dans la langue choisie : macros `t!`, `tf!`, `pl!`, `tc!`, `n!`, lecture des fichiers `langues/*.tsv`, relevé des textes du code | ✅ français, anglais |
| L1 | `core/doc` | Workspace : plusieurs documents typés, sélection, undo | à faire |
| L1 | `core/ext-api` | `Extension`, `Registry`, `CommandSpec`, `Host` (ordre des dépendances) | ✅ base |
| L2 | `core/scene` | scène neutre 2D/3D (polylignes, maillages) → rendu wgpu | à faire |
| L2 | `core/io` | registre d'importeurs/exporteurs | à faire |
| L3 | `ext/dao` | adaptateur CadCraft 0.22.1 : `Sketch` = moteur de dessin `cadcraft-engine` (commandes à invites, accroches, sélection, annuler), DXF/DWG par `cadcraft-io`, liste d'affichage `cadcraft-render` ; contours par calque | 🟡 dessin éditable |
| L3 | `ext/cao` | adaptateur SolidCraft 0.68.0 : lecture STEP et mesures (`solidcraft-kernel`), modèles `.sc` par leur aperçu 3D (`solidcraft-design-preview`), pièce en triangles pour la FAO ; vue 3D en lecture seule (`view3d`, rendu sur processeur de `solidcraft-viewport`) | 🟡 STEP, vue 3D |
| L3 | `ext/mkc` | projet `.mkc` : archive zip (`makercraft.json` + dessin CadCraft `.dxf`/`.dwg` + modèle SolidCraft `.sc`) ; machine, brut, brides, parcours | ✅ format 1 |
| L3 | `ext/c2d` | lecture des projets Carbide Create `.c2d` (formes, calques, outils, parcours) ; commande `c2d.info` | ✅ |
| L3 | import Galaad | lecture des dessins de la suite Galaad, envisagée pour les ateliers de technologie qui en ont encore | ⚪ envisagé |
| L3 | `ext/cam` | FAO 2.5D : découpe, poche, perçage, gravure ; G-code Grbl ASCII ; ISO réglable, NCP Isel, ISO pour GPilote (expérimental) ; simulation (`sim`) ; relief (`sculpture`, `carte`) ; usinages reconnus dans une pièce 3D (`reconnaitre`) | 🟡 laser à faire |
| L3 | `ext/nest` | imbrication : appelle Sparrow 0.3.0 (MIT, sur `jagua-rs` MPL-2.0) hors de l'interface, recontrôle écart, bords et nombre de pièces en double précision ; les pièces viennent de `dao::pieces` | 🟡 en test |
| L3 | `ext/tooldb` | banque d'outils (`banque/*.toml` compilée en SQLite) : catalogue, classes de machine, calcul Sorotec, valeurs perso ; profils de machines réelles (`banque/profils`, 3018 Pro : courses, pinces, outils 1 à 11, valeurs d'atelier) | ✅ |
| L3 | `ext/machine` | transports (série, TCP, émulateur), protocole Grbl 1.1/grblHAL, contrôleur et streaming, codes d'erreur ; gestes de pilotage communs (`Pilote`) ; Isel IMC4 sans Grbl (`isel` : trames `@0`, .nc traduit en `@0A`, envoi et journal des trames, émulateur) | ✅ v0.1 (aperçu G-code à faire) ; Isel : noyau (lot 21) |
| L3 | `ext/classe` | usage en classe : mot de passe du professeur, liste d'élèves et journal chiffrés, dépôts, file de passage, espace WebDAV | 🟡 jamais essayé sur un vrai Nuage |
| L3 | `ext/fiches` | fiches imprimables : modèles Typst (`typst-as-lib`, Typst 0.14 car krilla 0.8 est remplacé par la révision de craft-libs), PDF, aperçu en images, QR code | ✅ fiche outil, étiquette, fiche accessoire |
| L4 | `ui/assistant-ui` | fenêtre standard des assistants : étapes, aide, fond flouté (capture d'écran et flou sur processeur), champs communs ; trait `Assistant` | ✅ |
| L4 | `ui/assistant-parcours` | fenêtres de l'atelier CNC : création et réglages d'un parcours, bibliothèque d'outils, ordre conseillé, copies, confirmation | ✅ |
| L4 | `ui/assistant-reception` | assistant de réception d'un outil ; table des formes `formes.toml`, dessin coté 2D / relief, IA (copier-coller ou requête directe, clé dans le coffre Windows) | 🟡 |
| L4 | `ui/shell` | egui : coquille commune aux applis (prévue quand une 2e appli à ateliers existera) | à faire |
| app | `makercraft` | **application de bureau** : atelier CNC (fraisage 2,5D : Machine > Brut > Dessin > Parcours > Simulation > Usinage), Machines ; Laser, PCB, usinage 3D et gravure à venir ; hôte d'extensions | 🟡 |
| app | `makercraft-cli` | lister / exécuter les commandes | ✅ |
| app | `makercraft-send` | console Grbl et envoi de fichiers G-code ; `makercraft-send isel` : .nc vers une fraiseuse Isel (IMC4) | ✅ |
| app | `makercraft-c2d` | projet `.c2d` → G-code Grbl (un fichier par outil) | ✅ |
| app | `outils-dev` | binaire `bac-a-sable` : essai d'un assistant (`bac-a-sable reception`) avec de fausses données ; jamais distribué | ✅ |
| app | `c2d_to_nc` | fenêtre egui : glisser un `.c2d`, vérifications, export des `.nc` à côté du projet | ✅ |

Règle : une couche ne dépend que des couches inférieures ; le noyau ne connaît aucune extension.

Ateliers autonomes et intégrés (contrat `Atelier`, format de projet `.makercraft`) : voir `ateliers.md`.

## Textes et langues

Le français est écrit dans le code et sert de clé. `langues/en.tsv` est compilé dans l'exe ; les
autres langues sont des fichiers posés dans `langues/` à côté de l'exe, ou dans
`%APPDATA%\FeBe\MakerCraft\langues`, qui passe en dernier. Un texte absent s'affiche en anglais,
sinon en français. Le choix se fait dans Options > Général > Interface (« Automatique » suit Windows).

- Dans le code : `t!("Annuler")`, `tf!("{n} trou(s) de Ø {} mm", d)`, `pl!(n, "{n} pièce", "{n} pièces")`,
  `tc!("verbe", "Avance")` quand un mot a deux sens, `n!("Fond")` dans une table `const`, traduit
  à l'affichage par `t!(x)`.
- Les unités sont des valeurs insérées : « mm » et « mm/min » écrits après une valeur dans `tf!`
  deviennent `{unite}` et `{unite_avance}` dans le fichier, et la valeur qui les précède passe en pouces
  avec l'affichage.
- Tout se calcule et s'enregistre en mm. `langue::unites` convertit à l'affichage et à la saisie :
  `.unite(" mm")` sur un champ, `unites::longueur(v)`, `unites::nombre(v)` pour une valeur sans unité,
  `unites::texte(...)` autour d'un `format!`. Un texte enregistré ou relu passe par
  `unites::avec(false, ...)`. Le test `core/langue/tests/unites.rs` signale les oublis les plus courants.
- Le G-code en pouces (`G20`) est un réglage de sortie par machine (`Job::pouces`), sans lien avec
  l'affichage. Reprise et correction de calibrage suivent les positions en mm et réécrivent dans l'unité
  du programme.
- `langue::monnaie` écrit les prix : symbole, place et décimales des Options, sans conversion.
- Ce qui s'enregistre reste en français (familles d'accessoires, causes de casse, dossiers du
  Nuage, en-tête du journal) et se traduit à l'affichage.
- Les modèles Typst des fiches passent leurs textes par `t("...")`, avec les mêmes fichiers de langue.
  Un modèle recopié et modifié avant ce changement garde ses propres textes.
- Les noms de la banque fournie (outils, matières, machines) ont le contexte `banque` et passent par
  `makercraft_langue::banque(nom)` à l'affichage, jamais à l'enregistrement.
- `cargo xtask langues` relève les textes et met `en.tsv` et `modele.tsv` à jour, `--verifier` échoue
  s'il manque un texte anglais, `--essai` écrit une fausse langue allongée de 40 % pour repérer
  ce qui déborde.

## Contrat d'extension

Une extension implémente `Extension` (`id`, `label`, `depends_on`, `register`). L'hôte charge
un lot d'extensions dans l'ordre de leurs dépendances et refuse : doublons, dépendance absente ou
circulaire, commande hors de son espace de noms (`machine.*` pour l'extension `machine`).

Les extensions métier sont **compilées** avec l'app (features cargo) : pas de DLL, donc pas
d'`unsafe` ni d'ABI instable. Les extensions tierces viendront en WebAssembly, avec la même
surface `run(commande, json)` que celle prévue par SolidCraft (`docs/plugins.md` chez eux).

## Greffe de CadCraft et SolidCraft

Dépendances git épinglées sur leur dernière release stable, compilées telles quelles (détails et
procédure de mise à jour : `UPSTREAM.md`). Seuls des crates **sans interface graphique** sont liés :
`cadcraft-dxf`, `-doc`, `-geom`, `-engine`, `-io`, `-render` dans `ext/dao` ; `solidcraft-kernel`,
`-io`, `-viewport`, `-design-preview`, `solidcore-record`, `solidcore-tess` dans `ext/cao`. Leurs crates egui ne peuvent
pas cohabiter dans un même exécutable (chacun remplace `egui-wgpu` et `winit` par sa propre
version) : MakerCraft dessine ses vues lui-même (la 2D peint la liste d'affichage de CadCraft, la 3D
affiche l'image du moteur de rendu de SolidCraft).

Deux réglages du workspace, sans toucher à leurs sources : le `Cargo.lock` garde les crates `icu_*` en
2.3 (exigé par `cadcraft-fonts`), et `[patch.crates-io]` reprend la révision de `krilla` que
CadCraft épingle pour `craft-pdf` (Cargo ignore les patchs d'une dépendance).

## Application `makercraft`

```
apps/makercraft/src/
  main.rs        fenêtre (taille 1360 x 860, minimum 1024 x 680), icône, polices
  app.rs         barre d'accès rapide (logo, Fichier, Ouvrir, Enregistrer / Annuler / Rétablir
                 de l'atelier CNC, onglet du document ; à droite Extensions, Aide, état machine, Options),
                 ruban, barre d'état
  ribbon.rs      ruban façon SolidCraft / DraftSight : onglets, groupes nommés (nom en bas,
                 séparateurs), grands boutons libellé dessous, petits empilés par trois,
                 bascules ; repliable (double-clic sur l'onglet actif ou chevron). Chaque atelier
                 fournit ses onglets (`ribbon()`) et exécute les commandes (`command(id)`)
  switcher.rs    sélecteur d'ateliers façon « espace de travail » de SolidCraft (CATIA, SolidWorks) :
                 grand bouton à gauche du ruban, liste des ateliers, ceux à venir grisés
  options.rs     fenêtre Options façon GravéoCraft : catégories à gauche, onglets, une ligne par
                 réglage, Réinitialiser / Annuler / Appliquer ; une page par extension ; À propos
                 en six onglets (Auteur, Remerciements, Droits d'auteur, Sources, Mises à jour,
                 Contact), sur le modèle d'UIdeCraft
  about.rs       textes de l'À propos ; la bio de l'auteur vient de H:\_src\_commun\auteur\bio.txt,
                 copiée par build.rs (repli : assets/bio.txt)
  hote.rs        hôte d'extensions : machine, c2d, cam, dao, cao, mkc ; menu « Extensions » construit
                 depuis les CommandSpec ; fenêtre d'exécution d'une commande (paramètres JSON)
  ateliers/      mod.rs (familles CNC / Laser / PCB / Machines, écran « à venir »),
                 machines/ (page Machines en onglets : mod.rs en-tête, connexion, commandes ;
                 fiche.rs ; pilotage.rs ; vue.rs vue 3D / 2D au Painter ; equip.rs équipements
                 déclarés, référence des axes, garde des déplacements, droits maker / prof / élève),
                 cnc/ :
    mod.rs         atelier CNC : étapes Machine > Brut > Dessin > Parcours > Simulation > Usinage
                   (un onglet de ruban chacune), panneau de l'étape | dessin 2D | vue 3D, projet .mkc ;
                   à l'étape Dessin, colonne de droite à onglets (Propriétés, 3D, Commentaires)
    panels.rs      panneau de gauche de chaque étape (machine, brut et brides, arbre des contours
                   avec œil et cadenas, réglages des parcours, vérifications et durée, G-code)
    sketch_view.rs dessin 2D piloté par le moteur de CadCraft : clics et accroches, ligne de
                   commande (noms français acceptés, invites traduites), zoom, déplacement,
                   rectangle de sélection, menus du clic droit et du clic molette
    select_frame.rs cadre de sélection : poignées déplacer / échelle / rotation, appliquées par
                   les commandes move, scale, rotate de CadCraft (annulables)
    props.rs       Propriétés de la sélection (X, Y, taille, rayon, rotation, point de référence),
                   aussi dans la boîte des cotes (Entrée) ; commentaires par contour
    view3d.rs      vue 3D en lecture seule : image recalculée seulement quand la scène change,
                   rotation à la souris, zoom
    toolpaths.rs   parcours -> opérations de `ext/cam` (contour, poche, perçage, gravure),
                   ponts d'attache, copies en grille, numéros T, lignes 3D, contrôle des zones de
                   bridage sur tout le trajet ; l'ordre de la liste est l'ordre d'usinage
    arbre.rs       panneaux Outils et Parcours (arbre groupé par outil, glisser-déposer)
    fenetres.rs    ouverture et résultat des fenêtres de `ui/assistant-parcours`, annulation
    gamme.rs       ordre conseillé et sa raison, alertes d'ordre
    bridage.rs, securite.rs  brides et table ; contrôles avant l'envoi, poussières, liste à cocher
    ecriture.rs    fenêtre d'écriture du programme, formats par machine
    importer.rs, echanges.rs  import et export avec aperçu
    simulation.rs, cout.rs  enlèvement de matière ; durée et coût de revient
    relief3d.rs, piece2d.rs  relief et son usinage ; usinages d'une pièce 3D
    forme.rs, gadgets.rs, marqueterie.rs, serie.rs  outil de forme, incrustations, texte par copie
    modeles.rs     modèles de projets et de parcours
    outillage.rs   fiches de la banque et du magasin, vitesses conseillées, écarts avec le projet
  prefs.rs       préférences JSON (%APPDATA%\FeBe\MakerCraft\preferences.json), dernier atelier,
                 options du dessin, version passée
  update.rs      « Mettre à jour » : dernière version publiée sur GitHub, à la demande (curl)
  theme.rs       thème sombre par défaut (esprit GravéoCraft) et clair : bleu = design, orange = composants
  icons.rs       icônes vectorielles dessinées au Painter (pas d'emoji)
  widgets.rs     cartes, boutons, onglets, pastilles
```

- Ateliers disponibles : CNC - Fraisage 2,5D (ouvre `.mkc`, `.dxf`, `.dwg` ; un calque = un contour,
  chaque parcours choisit ses calques et son outil ; G-code Grbl, envoi vers l'atelier Machines) et
  Machines (Grbl par l'émulateur ou un port série). Usinage 3D, Gravure d'images, Laser et PCB
  affichent un écran « à venir » qui décrit ce qu'ils feront, sans bouton factice. Les projets
  `.c2d` restent le domaine de `c2d_to_nc`.
- Les ateliers sont des modules de l'appli en v0.1 ; le contrat `Atelier` et les coquilles
  autonomes de `ateliers.md` viendront quand un deuxième exécutable à ateliers sera fait.
- Sûreté machine : émulateur par défaut, confirmation avant d'envoyer un programme à une vraie
  machine, bouton Arrêt (pause puis reset) toujours visible une fois connecté.

## Échanges entre extensions (à venir)

La FAO ne connaît pas les types internes de CadCraft ou SolidCraft ; elle consomme des
fournisseurs neutres enregistrés par les extensions :

- `Profile2DSource` (dao, cao) : contours fermés, chemins ouverts, calque d'origine ;
- `SolidSource` (cao) : maillage, sections planes (tranches) ;
- `MachineSink` (machine) : capacités de la machine, envoi d'un programme G-code.

## Extension machine

Un thread contrôleur possède le transport ; l'interface envoie des `Command` et lit des `Event`
par canaux, sans jamais bloquer l'envoi. Le `Streamer` (logique pure, testée seule) décide quoi
envoyer : comptage de caractères dans le tampon de la carte (127 octets par défaut, taille réelle
lue par `$I` ou `Bf:`), modes tamponné / synchrone / répétition sur erreur, commandes manuelles
prioritaires sur le programme.

Règle de sûreté : dès qu'on ne sait plus ce que la carte a reçu (silence de 5 s, « ok » manquant alors
qu'elle se dit immobile), le `Streamer` se fige et seul un reset le libère ; aucune réponse n'est
inventée. `Command::Stop` freine (`!`), attend `Hold:0`, puis envoie le reset : la position reste bonne.
Fermer la liaison pendant un travail passe par le même arrêt. Avec `hold_m0`, une ligne `M0` seule n'est
pas envoyée : un `G4` court la remplace pour attendre la fin des mouvements, et la carte reste libre de
bouger. L'atelier Machines (`surete.rs`) décide alors du retour au coin de table et de la reprise par
`ProgramText::resume_after_pause`. Filet de sécurité : `tests/emulator_session.rs` rejoue des sessions
complètes contre l'émulateur (connexion, jog, 2000 lignes sans débordement, erreurs avec numéro
de ligne, alarme, pause/reset, taille de tampon, délai de connexion) et les pannes que l'émulateur sait
provoquer (`Pannes` : carte muette, « ok » perdu, redémarrage, freinage lent).

L'atelier Machines ne compose plus de commande Grbl : il demande des gestes au trait `Pilote`
(jog, retour au zéro pièce, déplacement en coordonnées machine, zéro pièce, Z sous cale, broche,
lecture de position), que le contrôleur Grbl écrit en `$J`, `G10`, `G53`, `M3`, `M5`. Seule la
console de l'onglet Pilotage envoie le texte tapé tel quel.

Isel IMC4 (`isel/`) : l'IMC4 ne lit pas de G-code. `nc::translate` traduit un programme de la FAO
en pas (`@0A` relatifs depuis des cibles absolues, broche `@0B`, pauses M0, attentes G4) et refuse
tout ce qui est propre à Grbl ; `runner::IselRun` les envoie un par un dans son fil, journalise
chaque octet et s'arrête proprement (253, 255 aussitôt après le `F`, broche coupée, position
relue). La fenêtre est dans `ateliers/machines/isel.rs`. Règles détaillées :
`docs/reference/isel-envoi-nc.md`.

Caméra : `camera.rs` lit un flux du réseau, `camera_usb.rs` une caméra branchée sur le poste (nokhwa,
Windows). Rien n'est enregistré, et la caméra USB se ferme trois secondes après le dernier regard.

Charly Robot (lot 22, expérimental, sans garantie, rien d'essayé sur machine) : la FAO écrit un
ISO pour GPilote (`cam::gcode::Dialect::Charly`, règles dans `docs/reference/gpilote-iso.md`).
Le dialogue avec la machine appartient à l'Interface Charly, un programme séparé et facultatif :
`apps/makercraft/src/interface_charly.rs` l'installe depuis Options > Machines (empreinte SHA-256,
licence acceptée), le lance et lui parle en JSON. Contrat : `docs/reference/modules-machines.md`.

## Feuille de route

1. v0.1 première appli de bureau : coquille à ateliers, DAO/CAO 2D (.c2d, DXF, STEP), FAO fraiseuse
   (.c2d vers .nc), pilotage Grbl (émulateur, série) ; envoyeur : transport série/TCP/émulateur,
   Grbl 1.1/grblHAL, console, jog, streaming.
2. v0.2 laser vectoriel : dessin → G-code, puissance/vitesse par calque, M4, passes, framing.
3. v0.3 raster : image → ligne à ligne, tramage, vectorisation.
4. v0.4 CNC : axe Z, palpage, heightmap, G54–G59.
5. CAO : SolidCraft, tranches → découpe laser, fraisage 2.5D.
