# Traduire MakerCraft

MakerCraft parle français et anglais. Une autre langue s'ajoute avec un fichier texte, sans programmer. Cette page explique comment le remplir et l'essayer. Pour annoncer votre langue ou poser une question, passez par l'[appel à traducteurs](https://github.com/FeBeSoft/makercraft/discussions/23) sur GitHub.

Il y a près de 4 900 textes, environ 30 000 mots. Vous pouvez avancer par petits bouts : ce qui n'est pas traduit s'affiche en anglais.

## Commencer

1. Ouvrez le dossier `langues`, à côté de `makercraft.exe`.
2. Copiez `modele.tsv` et donnez à la copie le code de votre langue : `es.tsv` pour l'espagnol, `de.tsv` pour l'allemand, `pt-BR.tsv` pour le portugais du Brésil.
3. Placez cette copie dans `%APPDATA%\FeBe\MakerCraft\langues` (créez le dossier `langues` s'il n'existe pas). Elle y reste quand vous changez de version.
4. Remplissez les quatre premières lignes, puis la dernière colonne.

Ne modifiez pas `modele.tsv` lui-même : MakerCraft l'ignore.

## Les quatre premières lignes

| Ligne | À écrire |
|---|---|
| `# langue :` | le nom de la langue, dans cette langue : Español, Deutsch |
| `# auteur :` | votre nom ou votre pseudo. Il s'affiche sous le choix de la langue |
| `# pluriel :` | la règle de pluriel, voir plus bas |
| `# decimale :` | le signe décimal, `,` ou `.` |

## Remplir le tableau

Les colonnes sont séparées par des tabulations : contexte, français, anglais, traduction. N'écrivez que dans la dernière. Le français sert à retrouver le texte : si vous le changez, la ligne ne marche plus.

- **Mots entre accolades.** `{nom}` ou `{n}` sont remplacés par une valeur. Gardez-les tels quels, dans l'ordre qui convient à votre langue. S'il en manque un, la ligne est laissée de côté.
- **`\n`** est un retour à la ligne. Gardez-le.
- **Contexte.** Quand la première colonne est remplie, elle précise le sens du mot. `banque` désigne un nom d'outil, de matière ou de machine fourni avec le logiciel.
- **Longueur.** Un bouton a peu de place. Restez proche de la longueur de l'anglais quand c'est possible.
- **Sécurité.** Pour les messages sur l'arrêt, la broche ou les déplacements, restez exact plutôt qu'élégant. En cas de doute, laissez la case vide : l'anglais s'affichera.

## Les pluriels

Les lignes au contexte `pluriel` donnent plusieurs formes, séparées par une barre : `{n} tool|{n} tools`. Leur nombre dépend de la règle choisie en tête du fichier.

| Règle | Formes | Langues |
|---|---|---|
| `aucun` | 1 | turc, hongrois, japonais |
| `un` | 2 | allemand, espagnol, italien, néerlandais |
| `zero-un` | 2 | portugais du Brésil |
| `slave` | 3 | russe, ukrainien |
| `polonais` | 3 | polonais |
| `tcheque` | 3 | tchèque, slovaque |

## Avec quel logiciel

Un éditeur de texte comme Notepad++ convient très bien. Enregistrez en UTF-8.

Dans un tableur, importez le fichier avec la tabulation comme séparateur et toutes les colonnes au format Texte. Sinon, il peut changer des nombres ou lire un texte comme une formule. Dans Excel, enregistrez en « Texte Unicode », puis remplacez l'extension `.txt` par `.tsv`.

## Essayer

Fermez MakerCraft et relancez-le. Choisissez votre langue dans **Options > Général**, onglet Interface, puis **Appliquer**. Si des lignes sont laissées de côté, MakerCraft en donne le nombre, la première et la raison.

L'aide n'existe qu'en français et en anglais : dans les autres langues, F1 ouvre l'aide anglaise.

## Envoyer votre travail

Joignez le fichier, dans un zip, à l'[appel à traducteurs](https://github.com/FeBeSoft/makercraft/discussions/23), ou envoyez-le à [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr). Une traduction partielle est la bienvenue. Elle sera distribuée avec MakerCraft, sous la même licence libre (GPL-3.0), avec votre nom ou votre pseudo.
