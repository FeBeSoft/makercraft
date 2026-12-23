# Sortie ISO pour GPilote (Charly Robot)

Mode **expérimental, sans garantie** (t164, lot 22). MakerCraft sert de FAO : le fichier est
chargé dans GPilote, qui reste seul à dialoguer avec la machine.

Dans l'atelier CNC, étape Usinage : bouton « Pour GPilote » (ruban ou panneau Programme), case
« Z0 sur le martyr ». Le code est dans `crates/ext/cam/src/gcode.rs` (`Dialect::Charly`,
`write_all_as`, `write_group_as`).

## Différences avec la sortie Grbl

| Point | Grbl | GPilote |
|---|---|---|
| Fins de ligne | LF | CRLF : en LF, GPilote refuse le fichier dès l'ouverture (erreur 302, essai du 14/12/2026) |
| Extension | `.nc` | `.iso` |
| En-tête | `G90 G94 G17` puis `G21` | `G90` seul ; G17 et G21 ne seraient que des remarques dans ERRISO.DAT, G94 est absent du sous-ensemble connu |
| Changement d'outil | commentaires puis `M0` | `T<n> M6` (GPilote accepte M6) |
| Premier mouvement | `G0 Z` seul | `G0 X Y Z` (GPilote veut un premier mouvement sur les trois axes), aussi après chaque `M6` |
| Arcs `G2` / `G3` | jusqu'au demi-tour | coupés en morceaux de 179° au plus (sous-ensemble ISO : arcs de moins de 180°) |
| Dégagement final | `G53` possible | jamais de `G53` : retour derrière le brut |
| Commentaires | entre parenthèses, ASCII | idem ; GPilote les garde comme textes |

## Z0

GPilote place son Z0 sur le dessus du martyr et ajoute l'épaisseur de brut saisie.

- Par défaut, le fichier garde **Z0 = dessus du brut** : saisir l'épaisseur du brut dans
  GPilote. Le commentaire d'en-tête rappelle la valeur à saisir.
- Case « Z0 sur le martyr » : tous les Z écrits remontent de l'épaisseur du brut, saisir **0**
  dans GPilote.

## À vérifier au premier essai réel

- Unité du `P` de `G4` (secondes chez Grbl, millisecondes dans certains ISO) : la temporisation
  de démarrage de broche (`G4 P2`) peut être trop courte ; la vitesse de broche se règle de
  toute façon à la main sur les Charly.
- Comportement de GPilote sur `T<n> M6` (position de changement d'outil, mesure de longueur).
- Lignes modales sans `G` (`X5 Y5` après un `G0`) : acceptées lors de l'essai du 14/12 en
  mode « Test sans robot ».

Essai conseillé : ouvrir le `.iso` dans GPilote en mode « Test sans robot » et regarder
ERRISO.DAT avant toute machine.

## Sortie .pcb

La même fenêtre propose le format propre à GPilote quand l'Interface Charly est installée : c'est
elle qui l'écrit ([modules-machines.md](modules-machines.md), commande `ecrire`).
