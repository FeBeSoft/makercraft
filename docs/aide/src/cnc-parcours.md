# Parcours

Un parcours associe un outil, une profondeur et un ou plusieurs contours du dessin. Le bouton **Ajouter un parcours** du ruban prend le contour courant ; le reste se règle dans le panneau de gauche. Les trajectoires s'affichent aussitôt dans les vues 2D et 3D.

## Les ponts d'attache

À la dernière passe d'une découpe, la pièce n'est plus tenue : elle vibre, se soulève ou se coince contre la fraise. Un pont est un petit bout de matière laissé au fond de la saignée. La pièce reste en place jusqu'au bout, et on la détache ensuite à la scie fine ou au ciseau.

Cochez **Laisser des ponts** dans la carte **Ponts d'attache**. Elle n'apparaît que pour les découpes : contour extérieur, contour intérieur, sur le trait.

La largeur est celle de la matière qui reste vraiment : la fraise se relève plus tôt pour tenir compte de son rayon. La hauteur se mesure depuis le dessous du brut. Une largeur de 4 mm et une hauteur de 2 mm conviennent au contreplaqué et au MDF ; pour une petite pièce en plastique, descendez à 1 mm de haut.

MakerCraft place les ponts tout seul, deux au moins par contour, sur les bords droits quand il y en a. Pour les choisir vous-même, travaillez dans la vue 2D :

- un clic sur le contour ajoute un pont ;
- un pont se déplace en le faisant glisser ;
- un clic puis la touche Suppr l'enlève.

**Replacer tout seuls** revient au placement automatique.

## Plusieurs copies sur la plaque

La carte **Copies sur la plaque** répète le dessin et tous ses parcours en colonnes et en rangées. Le dessin reste la pièce en bas à gauche : placez-le dans ce coin du brut avant de remplir. **Remplir la plaque** calcule le nombre de copies qui tiennent.

L'écart entre deux pièces vaut le diamètre de la fraise du contour extérieur. Deux pièces voisines partagent alors le même trait de coupe, et la fraise n'y passe qu'une fois. Décochez **Écart selon l'outil** pour l'agrandir ; chaque pièce a dans ce cas son propre tour. Si des copies sortent du brut, un avertissement s'affiche.

Par défaut, chaque parcours est fait sur toutes les pièces avant de passer au suivant. Avec **Finir chaque pièce avant la suivante**, une pièce est terminée avant d'attaquer sa voisine, ce qui permet d'arrêter en route sans perdre les premières. Dans les deux cas, chaque outil n'est monté qu'une fois.

Quand deux pièces sont proches, la fraise de l'une passe au ras des ponts de l'autre. MakerCraft la relève à cet endroit : les ponts de la voisine sont épargnés.

## Avant de lancer

L'étape **Simulation** liste les problèmes trouvés : passage dans une bride, profondeur plus grande que le brut, copie hors du brut. Si un trajet passe dans une zone de bridage, le G-code n'est pas écrit.

Pour un premier essai, prenez une chute, peu de copies, et gardez la main près de l'arrêt d'urgence.
