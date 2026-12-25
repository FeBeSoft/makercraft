# Texte et boîte à tenons

Ces deux fenêtres s'ouvrent depuis le groupe **Dessiner** de l'étape Dessin. Elles posent des tracés ordinaires : on les déplace, on les modifie et on les usine comme le reste.

## Écrire un texte

**Texte** avance en étapes : le texte, la police, la position, puis l'usinage. L'aperçu reste à droite. Trois genres de police existent.

Une police à **trait unique** se grave en un seul passage, avec une fraise en V ou une petite fraise boule. Elle convient aux prénoms et aux repères. MakerCraft en fournit douze, accents compris. Hershey Serif et Hershey Gothique doublent leurs traits pour imiter une lettre pleine.

Une police **pochoir** se découpe de part en part. De petites attaches relient l'intérieur des A, des O ou des 8 au reste de la plaque, et rien ne tombe. Quatre sont fournies : Allerta Stencil, Saira Stencil One, Black Ops One et Stardos Stencil.

Une **police du poste** (Arial, par exemple) donne des contours fermés. Vous pouvez les vider en poche, les graver en V ou les détourer. Dans une écriture liée, les lettres qui se touchent ne forment qu'un contour : un prénom détouré tient d'un seul morceau, sauf les accents et les points.

Le texte s'écrit droit, autour d'un cercle (en haut ou en bas) ou le long d'un tracé. Pour suivre un tracé, sélectionnez-le avant d'ouvrir la fenêtre. Un texte trop long pour son tracé est refusé.

**Contour** dit où va le texte : celui de l'objet sélectionné, sinon le contour courant. **Nouveau, au nom du texte** lui en donne un à lui, prêt à être choisi dans un parcours. Pour le corriger, annulez avec Ctrl+Z et rouvrez la fenêtre : elle a gardé vos réglages.

À l'étape **Usinage**, choisissez le parcours à régler ensuite : gravure pour un trait unique, gravure en V, poche ou détourage pour une lettre pleine. L'assistant du parcours s'ouvre une fois le texte posé, son contour déjà coché. **Seulement le dessin** s'arrête là ; c'est le choix proposé quand un parcours usine déjà ce contour.

## Un texte différent par copie

Pour graver trente porte-clés avec trente prénoms, dessinez-en un seul. Ouvrez **Texte**, choisissez **Un texte différent par copie** et gardez `!!nom!!` à l'endroit du prénom. L'étape **Liste** reçoit les prénoms, un par ligne, collés ou lus dans un fichier texte ou CSV.

Le modèle accepte plusieurs champs, par exemple `!!nom!!` puis `!!classe!!` à la ligne. La liste a alors une colonne par champ, séparées par un point-virgule. Une première ligne de titres (`nom;classe`) permet de donner les colonnes dans le désordre ; sans elle, l'ordre du modèle compte.

Le dessin montre le premier prénom. Réglez son parcours de gravure, puis ajoutez les copies à l'étape Imbrication : chacune prend la ligne suivante. MakerCraft prévient si un prénom dépasse de la pièce, si la liste est trop courte, ou s'il reste des lignes pour une autre plaque. Dans ce dernier cas, sélectionnez le texte, rouvrez la fenêtre et changez **Commencer à la ligne**.

Déplacez le texte comme vous voulez, les autres suivent. En revanche, un texte étiré ou modifié point par point ne correspond plus à la liste, et MakerCraft le dit. Les noms sont enregistrés dans le fichier .mkc : pensez-y avant de le partager.

## Construire une boîte à tenons

Mesurez d'abord la plaque au pied à coulisse. Un contreplaqué vendu pour 5 mm en fait souvent 4,7 ou 5,2, et l'assemblage s'en ressent. L'épaisseur saisie donne la profondeur des encoches, et devient celle du brut.

Les cotes sont extérieures ou intérieures, au choix. Le dessus peut être posé, assemblé comme le fond, ou absent. La largeur des tenons est ajustée pour en loger un nombre impair entre deux coins.

Le **jeu** élargit chaque encoche. Avec 0,1 mm, les pièces s'emboîtent en serrant un peu ; essayez sur une chute avant de couper toute la boîte.

À la fin, MakerCraft propose le parcours de découpe : contour extérieur, sur toute l'épaisseur, angles dégagés pour que les tenons aillent au fond, et ponts pour tenir les pièces.
