# Parcours

Un parcours associe un outil, une profondeur et un ou plusieurs contours du dessin. Les trajectoires s'affichent aussitôt dans les vues 2D et 3D.

## Les outils de la pièce

L'étape **Outils** garde la liste des outils qui serviront. **Bibliothèque** ouvre la banque et le magasin ; cochez ceux que vous voulez avoir sous la main. Le projet en garde une copie : il se relit sur un autre poste, même si la banque n'est pas la même.

Si une fiche change ensuite dans l'atelier Outils, l'étape montre les valeurs du projet à côté de celles de la fiche. **Reprendre la fiche** met la copie à jour. Rien ne change sans votre accord. En mode élève, seuls les outils ouverts aux élèves sont proposés.

Le numéro T écrit dans le G-code est celui du magasin. Un outil hors magasin reçoit le premier numéro libre.

## Créer un parcours

Un bouton du ruban (**Contour extérieur**, **Poche**, **Perçage**...) ouvre l'assistant. Il demande les contours, puis l'outil, puis les profondeurs et les vitesses, et les ponts pour une découpe. Les vitesses viennent de la banque, pour la matière et la machine du projet ; vous pouvez les changer, la valeur conseillée reste affichée à côté.

La **profondeur de départ** vaut 0 quand on part du dessus du brut. Pour graver au fond d'une poche de 3 mm, mettez 3 : la fraise ne repasse pas dans le vide. Attention, si la poche n'est pas creusée avant, l'outil plonge d'un coup dans la matière.

Un double-clic sur un parcours rouvre ses réglages.

## L'ordre d'usinage

Le panneau de gauche montre les parcours dans l'ordre où ils seront faits, rassemblés par outil. Faites glisser un parcours ou un groupe pour le déplacer. La case à gauche l'ignore sans le supprimer.

**Ordre conseillé** propose une gamme : perçages, poches et gravures, puis les découpes intérieures, et le contour extérieur en dernier, puisque la pièce se détache. À règles égales, il cherche le moins de changements d'outil. Chaque ligne dit pourquoi. Vous appliquez, ou vous gardez votre ordre.

Un même outil placé à deux endroits de la liste est monté deux fois.

Ctrl+Z annule le dernier changement de parcours, suppression comprise.

## Les ponts d'attache

À la dernière passe d'une découpe, la pièce n'est plus tenue : elle vibre, se soulève ou se coince contre la fraise. Un pont est un petit bout de matière laissé au fond de la saignée. La pièce reste en place jusqu'au bout, et on la détache ensuite à la scie fine ou au ciseau.

Cochez **Laisser des ponts** dans les réglages du parcours, ou utilisez **Ponts d'attache** dans le ruban. Ce choix n'existe que pour les découpes : contour extérieur, contour intérieur, sur le trait. Un contour extérieur en a d'office.

La largeur est celle de la matière qui reste vraiment : la fraise se relève plus tôt pour tenir compte de son rayon. La hauteur se mesure depuis le dessous du brut. Une largeur de 4 mm et une hauteur de 2 mm conviennent au contreplaqué et au MDF ; pour une petite pièce en plastique, descendez à 1 mm de haut.

MakerCraft place les ponts tout seul, deux au moins par contour, sur les bords droits quand il y en a. Pour les choisir vous-même, travaillez dans la vue 2D :

- un clic sur le contour ajoute un pont ;
- un pont se déplace en le faisant glisser ;
- un clic puis la touche Suppr l'enlève.

**Replacer tout seuls** revient au placement automatique.

## Plusieurs copies sur la plaque

Le bouton **Copies...** du ruban répète le dessin et tous ses parcours en colonnes et en rangées. Le dessin reste la pièce en bas à gauche : placez-le dans ce coin du brut avant de remplir. **Remplir la plaque** calcule le nombre de copies qui tiennent.

L'écart entre deux pièces vaut le diamètre de la fraise du contour extérieur. Deux pièces voisines partagent alors le même trait de coupe, et la fraise n'y passe qu'une fois. Décochez **Écart selon l'outil** pour l'agrandir ; chaque pièce a dans ce cas son propre tour. Si des copies sortent du brut, un avertissement s'affiche.

Par défaut, chaque parcours est fait sur toutes les pièces avant de passer au suivant. Avec **Finir chaque pièce avant la suivante**, une pièce est terminée avant d'attaquer sa voisine, ce qui permet d'arrêter en route sans perdre les premières. Dans les deux cas, les copies n'ajoutent pas de changement d'outil.

Quand deux pièces sont proches, la fraise de l'une passe au ras des ponts de l'autre. MakerCraft la relève à cet endroit : les ponts de la voisine sont épargnés.

## Avant de lancer

L'étape **Simulation** liste les problèmes trouvés : passage dans une bride, profondeur plus grande que le brut, copie hors du brut. Si un trajet passe dans une zone de bridage, le G-code n'est pas écrit.

Pour un premier essai, prenez une chute, peu de copies, et gardez la main près de l'arrêt d'urgence.
