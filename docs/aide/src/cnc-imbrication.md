# Imbrication (en test)

L'imbrication range les pièces du dessin sur la plaque en perdant le moins de matière possible. Cette fonction est **en test** : elle n'a pas encore servi sur une vraie machine. Regardez le rangement, puis la simulation, avant d'usiner.

Le bouton **Imbrication (en test)** se trouve à l'étape Parcours, à côté des copies.

## Ce qui compte comme une pièce

Un contour fermé forme une pièce avec tout ce qu'il contient : trous, poches, gravures, points de perçage. L'ensemble se déplace et se copie d'un bloc. Deux contours qui se croisent donnent une seule pièce.

Un rectangle dessiné autour de toute la plaque prendrait donc toutes les pièces avec lui. Supprimez-le, ou mettez-le sur le calque « Construction », que l'imbrication ignore comme le calque « Cotes ».

Les tracés ouverts placés hors de toute pièce ne bougent pas. La fenêtre vous en donne le nombre.

## Régler et calculer

Indiquez la quantité de chaque pièce (celle des copies en grille est proposée), puis les rotations permises. Choisissez **demi-tour** pour garder le fil du bois dans le même sens, **aucune** si les pièces doivent rester comme vous les avez dessinées.

L'écart proposé est la place demandée par la fraise du contour extérieur. Vous pouvez l'augmenter, par exemple pour laisser de la matière autour des ponts. Créez le parcours de découpe avant d'ouvrir la fenêtre : sans lui, l'écart proposé est de 3,175 mm.

**Calculer** lance la recherche pour la durée choisie, et l'aperçu montre le meilleur rangement trouvé. **Arrêter** garde ce résultat. Si tout ne tient pas, la fenêtre donne la longueur de plaque qu'il faudrait et **Placer** reste grisé.

## Rangées imposées

Avec **Rangement : en rangées imposées**, vous choisissez le nombre de rangées, par exemple 2. Chaque pièce garde son sens et prend une case de la taille de la plus grande pièce, de gauche à droite puis vers le fond. Le nombre de colonnes découle de la quantité. **Calculer** donne le résultat tout de suite. Si les rangées ne tiennent pas dans la profondeur de la plaque, la fenêtre le dit.

## Après le rangement

**Placer** modifie le dessin ; les parcours suivent, car ils portent sur les calques. Ctrl+Z à l'étape Dessin remet les pièces où elles étaient. Les pièces posées sont des objets ordinaires du dessin : pour en retirer une, sélectionnez-la par une fenêtre (contour, trous et gravures) et supprimez-la. Les copies en grille sont retirées. Les ponts, les départs et les dégagements posés à la main repassent en automatique : replacez-les si besoin.

Les pièces ne sont pas rangées dans les trous des autres, et une pièce n'est jamais retournée en miroir.

Le calcul est fait par [Sparrow](https://github.com/JeroenGar/sparrow) (Jeroen Gardeyn, licence MIT). MakerCraft contrôle ensuite lui-même l'écart et les bords, et refuse un rangement qui ne les respecte pas.
