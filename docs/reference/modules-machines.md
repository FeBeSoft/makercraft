# Modules de machines : programme séparé, dialogue JSON

Un module pilote ou écoute une famille de machines que MakerCraft ne connaît pas lui-même. C'est
un exécutable à part : MakerCraft le lance, écrit sur son entrée standard et lit sa sortie
standard. Aucun code n'est partagé et MakerCraft reste complet sans module. Le premier est
l'[Interface Charly](https://github.com/FeBeSoft/charly-interface).

## Règles

- Lancement : `<programme> service`. Fin de l'entrée standard = le programme ferme sa liaison et
  s'arrête.
- Une requête par ligne, une réponse par ligne, JSON en UTF-8, dans l'ordre des requêtes.
- Requête : `{"id": 1, "cmd": "..."}` et les champs de la commande.
- Réponse : `{"id": 1, "ok": true, ...}` ou
  `{"id": 1, "ok": false, "code": "...", "erreur": "phrase pour l'utilisateur"}`.
- Contrat `interface: 1`. Des champs et des commandes peuvent s'ajouter sans changer ce numéro ;
  un changement incompatible le fait passer à 2, et MakerCraft refuse un numéro qu'il ignore.

## Commandes

| `cmd` | Champs | Réponse |
|---|---|---|
| `bonjour` | | `interface`, `nom`, `version`, `famille`, `experimental` (avertissement), `capacites` |
| `profils` | | `profils` : `id`, `nom`, `course_mm`, `pas_par_mm`, `vitesse_max_mm_min` |
| `ports` | | `ports` : `nom`, `description` |
| `ouvrir` | `mode` : `emulateur` (`profil`), `ecoute` (`pc`, `carte`, `vitesse`) ou `machine` | `mode` |
| `etat` | | `liaison`, puis `position_mm` ou `octets_pc` / `octets_carte`, `paquets`, `coupure` |
| `essai` | | état après une démonstration sur l'émulateur |
| `envoyer`, `pause`, `reprise` | à définir | |
| `arret` | | |
| `journal` | `fichier` (facultatif) | `fichier` ou `texte`, `paquets` |
| `lire` | `fichier` | `genre` (`dessin` ou `trajet`), `brut`, `calques`, `points`, `gcode` |
| `ecrire` | `format` (`pcb`), `fichier`, `entete`, `programme` | `fichier`, `octets` |
| `fermer`, `quitter` | | |

Codes d'erreur : `json`, `requete`, `inconnue`, `non_disponible`, `deja_ouverte`, `fermee`,
`mode`, `profil`, `port`, `liaison`, `fichier`, `format`, `vide`.

`lire` et `ecrire` existent depuis l'Interface Charly 0.2 et sont annoncées dans `capacites`. Elles
ne demandent aucune liaison ouverte.

## Dessins et programmes

Le module ouvre lui-même le `fichier` et rend un dessin neutre, en millimètres, vu de dessus :

```json
{ "genre": "dessin", "brut": [90, 50, 3], "points": [[5, 6]],
  "calques": [ { "nom": "plan 1", "traces": [ { "points": [[0, 0], [10, 0]], "ferme": false } ] } ] }
```

`brut` peut être `null`. `points` : points isolés, souvent des trous. Un `trajet` porte aussi le même
programme en `gcode` (Grbl), pour l'atelier Machines.

Pour `ecrire`, MakerCraft donne un programme dont les hauteurs et les textes sont déjà faits :

```json
{ "titre": "MakerCraft - Essai", "matiere": "Hêtre", "brut": [90, 50, 9], "notes": ["..."],
  "z_sur": 10, "fin": [0, 60],
  "outils": [ { "numero": 3, "nom": "...", "diametre": 2, "operations": [
    { "notes": ["..."], "tr_min": 12000, "trajet": [[5, 5, 1], [5, 5, -2, 300]] } ] } ] }
```

Dans `trajet`, trois nombres sont un déplacement rapide et quatre un travail (avance en mm/min).
`tr_min` absent ou `null` : la broche n'est pas mise en route.

L'Interface Charly répond `non_disponible` à `envoyer`, `pause`, `reprise` et au mode
`machine` : elle n'émet rien vers une vraie machine tant que la liaison n'est pas confirmée.

## Installation

Chaque version publiée joint à son archive un `version.json` :

```json
{ "interface": 1, "version": "0.1.0", "archive": "https://github.com/.../x.zip", "sha256": "..." }
```

MakerCraft n'accepte que les adresses du dépôt du module, vérifie l'empreinte, affiche la licence
de l'archive, installe dans `%LOCALAPPDATA%\FeBe\MakerCraft\modules\<module>` et n'écarte
l'ancienne version qu'après une réponse correcte à `bonjour`. Un dossier commun peut servir tous
les postes d'un établissement (Options > Machines).
