# Imbrication (en test)

L'imbrication range les pièces du dessin sur la plaque en perdant le moins de matière possible. Cette fonction est **en test** : elle n'a pas encore servi sur une vraie machine. Regardez le rangement, puis la simulation, avant d'usiner.

L'imbrication ne recopie pas le dessin. Elle garde, dans le projet, la place de chaque copie sur la plaque (position et angle), et tous les parcours sont rejoués sur chacune. Le dessin reste une seule pièce, que vous modifiez comme d'habitude : les copies suivent.

Tout se passe dans l'onglet **Imbrication** du ruban, juste après l'étape Parcours. On y reste après chaque opération.

## Ce qui compte comme une pièce

Tout le dessin forme une seule pièce, avec ses trous, poches, gravures et points de perçage. Pour le rangement, MakerCraft prend l'enveloppe des contours que découpent les parcours (contour extérieur ou intérieur) : les creux de la pièce ne sont pas remplis par une autre.

Le calque « Construction » et le calque « Cotes » ne comptent pas.

## Régler et calculer

**Imbriquer** ouvre la fenêtre de calcul. Indiquez le nombre de pièces sur la plaque, dessin compris (celui des copies en grille est proposé), puis les rotations permises. Par défaut, aucune rotation : les pièces restent comme vous les avez dessinées. Choisissez **demi-tour** pour garder le fil du bois dans le même sens.

L'écart proposé est la place demandée par la fraise du contour extérieur. Vous pouvez l'augmenter, par exemple pour laisser de la matière autour des ponts. Créez le parcours de découpe avant d'imbriquer : la pièce est tirée des contours que découpent les parcours, et sans parcours la fenêtre ne s'ouvre pas.

**Calculer** lance la recherche pour la durée choisie, et l'aperçu montre le meilleur rangement trouvé. **Arrêter** garde ce résultat. Si tout ne tient pas, la fenêtre donne la longueur de plaque qu'il faudrait et **Placer** reste grisé.

## Rangées imposées

Avec **Rangement : en rangées imposées**, vous choisissez le nombre de rangées, par exemple 2. Chaque pièce garde son sens et prend une case de la taille de la plus grande pièce, de gauche à droite puis vers le fond. Le nombre de colonnes découle de la quantité. **Calculer** donne le résultat tout de suite. Si les rangées ne tiennent pas dans la profondeur de la plaque, la fenêtre le dit.

## Après le rangement

**Placer** déplace le dessin sur une des pièces rangées, et les autres deviennent des copies. Les ponts, les départs et les dégagements posés à la main suivent le dessin et valent sur chaque copie. Ctrl+Z remet tout comme avant.

**Recentrer** amène l'ensemble des pièces au milieu du brut, sans changer leur disposition. Les formes et les cotes restent les mêmes ; le dessin de départ se déplace avec ses copies, et Ctrl+Z le remet en place.

## Retoucher une copie à la main

Chaque copie porte une poignée en son centre. Un clic sur la poignée (ou sur la copie dans la liste du panneau de gauche) la choisit ; un cadre orange l'entoure. Ensuite :

- glissez la poignée pour la déplacer, ou tapez son centre X et Y dans le panneau ;
- tapez un angle quelconque, ou prenez 0°, 90°, 180° ou 270° d'un clic. **Tourner de 90°** et **Demi-tour** du ruban font de même. La copie tourne autour de son centre, par rapport au plateau ;
- **Retirer** l'enlève de la plaque. Ctrl+Z la remet.

Des copies en grille se changent en copies posées dès qu'on en tourne, déplace ou retire une. **Grille...** et **Remplir la plaque** reviennent à une grille régulière, **Une seule pièce** enlève toutes les copies.

Le panneau signale une copie qui dépasse du brut, et deux copies trop proches pour que la fraise passe entre elles, avec leurs numéros. Il compare le tour des pièces sans leurs creux : une pièce en L peut être signalée alors que sa voisine tient dans son angle.

À cette étape, chaque copie a sa couleur, la même en 2D et en 3D. Aux autres étapes, toutes les copies sont en violet, pour ne pas les confondre avec le dessin, en bleu.

## Poser des pièces venues d'autres projets

**Fichiers .mkc** range sur la plaque des pièces dessinées dans d'autres projets. Il faut partir d'un projet sans parcours : réglez sa machine et son brut, puis ouvrez cette fenêtre, ajoutez les fichiers et indiquez le nombre d'exemplaires de chacun. Le calcul est le même que pour les copies.

Rien n'est recopié. Le projet garde le chemin des fichiers et la place de chaque pièce ; si vous modifiez une pièce dans son propre projet, la plaque suit. Un fichier déplacé est cherché à côté du projet de la plaque : pour emporter l'ensemble, mettez tout dans le même dossier. S'il reste introuvable, MakerCraft refuse d'écrire le programme.

Chaque pièce garde ses parcours, ses outils, ses vitesses, ses ponts et ses profondeurs. La machine, le brut et les brides sont ceux de la plaque. Un avertissement s'affiche si l'épaisseur ou la matière ne sont pas les mêmes. Les parcours d'un même outil sont regroupés pour limiter les changements.

Le relief, le surfaçage, le second montage d'une pièce et ses propres copies ne sont pas repris.

## Régler les ponts de toutes les pièces

Les points orange de la vue montrent les ponts d'attache du dessin et de chaque copie. La carte **Ponts d'attache** du panneau de gauche règle leur nombre, leur largeur et leur hauteur pour toutes les pièces à la fois, parcours par parcours. **Taille conseillée** reprend les valeurs proposées pour la matière, l'épaisseur et la fraise.

Pour déplacer un pont, choisissez le parcours à l'étape Parcours et faites-le glisser sur le dessin : les copies suivent.

## Un prénom différent par copie

Le bouton **Texte** de l'étape Dessin sait écrire un texte différent sur chaque copie. Voir [Texte et boîte à tenons](cnc-texte.md#un-texte-différent-par-copie). La fenêtre **Imbriquer** propose alors autant de pièces que la liste a de lignes, et la liste des copies montre le nom que chacune portera. Si vous retirez une copie, les noms suivants se décalent d'une place.

## Limites

Les pièces ne sont pas rangées dans les trous des autres, et une pièce n'est jamais retournée en miroir.

Le calcul est fait par [Sparrow](https://github.com/JeroenGar/sparrow) (Jeroen Gardeyn, licence MIT). MakerCraft contrôle ensuite lui-même l'écart et les bords, et refuse un rangement qui ne les respecte pas.
