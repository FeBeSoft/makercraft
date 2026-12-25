# Extensions

MakerCraft est fait de plusieurs modules : pilotage des machines, dessin, 3D, calcul des parcours, lecture des projets. Chacun fournit quelques commandes à part, utiles pour examiner un fichier ou comprendre un message de la machine. Elles ne servent pas pour usiner au quotidien.

Dans **Options**, chaque extension a sa page. Rien n'est à installer : elles sont livrées avec MakerCraft.

## Lancer une commande

1. Ouvrez **Options**, puis la page de l'extension dans la colonne de gauche.
2. Cliquez sur **Exécuter...** en face de la commande.
3. Remplissez les paramètres et cliquez sur **Exécuter**. Le résultat s'affiche dessous.

Les paramètres s'écrivent en JSON : des noms entre guillemets, suivis de leur valeur, le tout entre accolades. Une commande sans paramètre garde `{}`. Dans un chemin Windows, doublez chaque barre : `C:\\Projets\\plaque.mkc`. Le séparateur décimal est toujours le point.

Pour lire le message de votre machine « erreur 22 », lancez **Expliquer une erreur** avec :

`{"code": 22}`

## Garder les commandes sous la main

**Options > Général > Menu « Extensions »** ajoute un menu dans la barre du haut, avec toutes les commandes rangées par sujet. Il est masqué au départ.

## Les commandes

| Commande | Paramètres | Résultat |
|---|---|---|
| `machine.info` | aucun | Cartes reconnues et liaisons possibles |
| `machine.ports` | aucun | Ports série du poste |
| `machine.parse` | `{"line": "error:22"}` | Réponse de la carte, décodée |
| `machine.error` | `{"code": 22}` | Sens d'une erreur Grbl |
| `machine.alarm` | `{"code": 1}` | Sens d'une alarme Grbl |
| `machine.setting` | `{"id": 110}` | Sens d'un réglage `$` |
| `machine.jog_line` | `{"x": 5, "feed": 600}` | Ligne de déplacement, affichée sans être envoyée |
| `mkc.info` | `{"path": "..."}` | Contenu d'un projet MakerCraft |
| `dao.info` | aucun | Version du moteur de dessin |
| `dao.dxf_info` | `{"path": "..."}` | Contours, calques et taille d'un DXF |
| `cao.info` | aucun | Version du moteur 3D |
| `cao.step_info` | `{"path": "..."}` | Pièces, volumes et cotes d'un STEP |
| `c2d.info` | `{"path": "..."}` | Contenu d'un projet Carbide Create |
| `cam.c2d_info` | `{"path": "..."}` | Parcours et durée d'un projet Carbide Create |
| `cam.c2d_gcode` | `{"path": "...", "out": "..."}` | Écrit le G-code du projet dans le dossier `out` |

`cam.c2d_gcode` est la seule commande qui écrit des fichiers. Sans `out`, ils vont à côté du projet. `"single": true` réunit tout dans un seul fichier, et `"preview": false` évite l'aperçu.

Aucune commande ne fait bouger la machine.

## En ligne de commande

Le code source contient aussi `makercraft-cli`, pour les scripts. Il connaît les commandes `machine` et `cam` seulement. `makercraft-cli list` les affiche, `makercraft-cli run machine.error "{\"code\": 22}"` en lance une. Il n'est pas livré avec MakerCraft : il faut le compiler.
