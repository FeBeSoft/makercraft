# Parcours

Un parcours associe un outil, une profondeur et un ou plusieurs contours du dessin. Les trajectoires s'affichent aussitôt dans les vues 2D et 3D.

## Les outils de la pièce

L'étape **Outils** garde la liste des outils qui serviront. **Bibliothèque** ouvre la banque et le magasin ; cochez ceux que vous voulez avoir sous la main. Le projet en garde une copie : il se relit sur un autre poste, même si la banque n'est pas la même.

Si une fiche change ensuite dans l'atelier Outils, l'étape montre les valeurs du projet à côté de celles de la fiche. **Reprendre la fiche** met la copie à jour. Rien ne change sans votre accord. En mode élève, seuls les outils ouverts aux élèves sont proposés.

Le numéro T écrit dans le G-code est celui du magasin. Un outil hors magasin reçoit le premier numéro libre.

## Créer un parcours

Un bouton du ruban (**Contour extérieur**, **Poche**, **Perçage**...) ouvre l'assistant. Il avance dans le même ordre pour tous les parcours : les contours, le type, l'outil, les profondeurs, la coupe en ébauche puis en finition, et les ponts pour une découpe. Une étape qui ne sert pas au parcours choisi n'apparaît pas.

À droite, un aperçu montre le dessin : un clic sur un tracé choisit son contour, qui passe en orange. Aux étapes suivantes, un clic sur l'aperçu bascule entre la coupe et le dessin. Le type et les contours se changent aussi sur un parcours déjà créé, en le rouvrant.

Les vitesses viennent de la banque, pour la matière et la machine du projet ; vous pouvez les changer, la valeur conseillée reste affichée à côté.

L'étape **Profondeurs** commence par la **profondeur totale** et la **profondeur de passe**. La vue en coupe en dessous suit ce que vous tapez : le brut, le martyr, la place de la fraise, les passes en pointillés et les ponts.

La **profondeur de départ** vaut 0 quand on part du dessus du brut. Pour graver au fond d'une poche de 3 mm, mettez 3 : la fraise ne repasse pas dans le vide. Attention, si la poche n'est pas creusée avant, l'outil plonge d'un coup dans la matière.

Un double-clic sur un parcours rouvre ses réglages.

## Le sens et les finitions

Ces réglages n'apparaissent pas en mode élève.

En **opposition**, réglage de départ, la fraise pousse contre la matière ; une petite machine s'en sort mieux ainsi. En **avalant**, l'état de surface est souvent plus net, mais la fraise tire la pièce vers elle : il faut une machine sans jeu.

Une poche se vide en anneaux, ou **en lignes** à l'angle de votre choix. Le bord est alors suivi à la fin de chaque passe, pour effacer les marches laissées par les lignes.

Pour une cote juste, laissez 0,2 à 0,3 mm sur les flancs et cochez **Finir les flancs** : la fraise refait un tour en une seule hauteur, sans trace de passe. Le fond a sa propre surépaisseur et sa propre finition. L'ébauche peut être confiée à un autre parcours, avec une plus grosse fraise : mettez-la dans ce cas sur « Déjà faite par un autre parcours ».

La profondeur de passe est un maximum. Pour 5 mm par 2 mm au plus, MakerCraft fait trois passes de 1,67 mm.

## Une fine peau au lieu des ponts

Pour une plaque mince (contreplaqué, OSB), mettez 0,2 à 0,5 mm dans **Laisser au fond** d'un contour qui traverse, sans finition du fond. La pièce reste tenue par cette peau, que vous coupez au cutter. Décochez alors **Laisser des ponts**.

## Entrer dans la matière et en sortir

Par défaut, la fraise plonge tout droit. Les fraises plates bon marché coupent mal au centre ; le groupe **Entrée et sortie** propose trois autres façons de descendre.

| Entrée | Ce que fait la fraise |
|---|---|
| Arc tangent | Elle plonge dans la chute, puis rejoint le contour en quart de cercle |
| Hélice | Elle descend en tournant, dans la chute ou au milieu de la poche |
| Rampe | Elle descend en avançant le long du trajet |

La **sortie en arc** et le **recouvrement** effacent la marque laissée là où le tour se referme. Les arcs restent dans la chute : s'ils touchaient la pièce ou une copie voisine, ils sont réduits ou déplacés, et sans place du tout la fraise descend en rampe. Entre deux copies qui partagent une saignée, la portion restante se fait en plongée droite.

Pour choisir où la fraise entre, sélectionnez le parcours puis **Points de départ** dans le ruban : glissez le point, ou cliquez sur le contour. Un pont d'attache garde sa place, le départ se met à côté.

## Vider les coins pour un assemblage

Une fraise ronde laisse un arrondi dans les coins rentrants, et un tenon à angle vif n'y entre pas. **Coins rentrants**, dans les réglages d'un contour ou d'une poche, ajoute un petit aller-retour dans chaque coin.

| Dégagement | Encoche |
|---|---|
| À 45° | Un peu dans les deux parois |
| Horizontal | Dans la paroi gauche ou droite |
| Vertical | Dans la paroi haute ou basse |

Le dégagement suit le diamètre de l'outil : rien à refaire dans le dessin si vous changez de fraise. Pour régler les coins un par un, choisissez **Dégagements** dans le ruban, puis cliquez sur un coin jusqu'au dégagement voulu. La commande Dégagements de l'étape Dessin existe toujours ; n'utilisez pas les deux sur le même coin.

## Finir une poche avec une petite fraise

Videz d'abord la poche avec une grosse fraise. Créez ensuite une deuxième poche sur les mêmes contours, avec une fraise plus petite, et choisissez **Ce qu'une grosse fraise a laissé** dans **Reprise de matière**. Le parcours ne passe alors que dans les coins et les endroits étroits.

## Graver en V

**Gravure en V** convient aux lettres et aux motifs fermés. La fraise suit le milieu des formes et descend d'autant plus que le trait est large ; ses flancs touchent les deux bords et les coins restent vifs. L'angle de la fraise doit être renseigné dans sa fiche.

Un tracé ouvert, comme un texte à trait unique, n'a pas de largeur : la fraise le suit à la profondeur réglée. Vous pouvez choisir les deux dans le même parcours.

La profondeur réglée n'est jamais dépassée. Une forme trop large garde un fond plat, vidé à la pointe ou laissé en relief. Pour un fond net, passez avant une poche à la fraise droite : l'assistant donne la surépaisseur à laisser sur les flancs.

## Chanfreiner une arête

**Chanfrein** abat l'arête d'une pièce ou d'un trou avec une fraise en V. Indiquez la largeur vue de dessus ; la profondeur s'en déduit. Faites-le avant la découpe, tant que la pièce tient au brut.

## Texturer un fond

**Texture** remplit une forme de petits coups de gouge, de longueur et de profondeur un peu irrégulières. **Un autre** tire de nouveaux coups.

## Percer

L'assistant **Perçage** avance en étapes, avec la vue en coupe du trou à droite, sur toute la hauteur : elle suit chaque réglage, fraisure comprise. Un clic sur l'aperçu passe à la vue en relief, la même plaque sciée par le milieu du trou, et un autre revient à la coupe.

1. **Parcours** : choisissez le contour qui porte les cercles, dans la liste ou d'un clic sur l'aperçu du dessin. S'il y a des cercles de plusieurs diamètres, indiquez celui à percer.
2. **Type de trou** : un clic sur la vignette.
3. **Outil** : l'outil proposé peut être remplacé par un autre de la liste.
4. **Perçage** : le diamètre des trous, qui change la cote percée sans toucher au dessin (**Comme le dessin** la remet), l'épaisseur du brut rappelée, la profondeur totale (**Tout le brut**, ou 0,2 mm de plus pour déboucher), le départ, puis la façon de faire le trou selon l'outil.
5. **Fraisure, outil 2** : seulement pour un trou fraisé au foret. Donnez le diamètre en surface et choisissez la fraise conique : 6,5 mm avec une fraise à 90° font un cône de 3,25 mm. Le calcul suppose une pointe vive. Si la vôtre a un méplat, le trou sera plus large ; essayez sur une chute.
6. **Coupe : ébauche** : les vitesses de l'outil, et celles de la fraise conique s'il y en a une.
7. **Coupe : finition** : seulement quand une fraise tourne dans le trou. Un foret n'a pas de passe de finition, l'étape disparaît.

Un trou fraisé au foret donne **deux parcours liés**, la fraisure puis le perçage. Un double-clic sur l'un ou l'autre rouvre l'assistant pour les deux à la fois ; repasser en trou simple retire la fraisure.

Un **trou étagé** a plusieurs diamètres dans le même axe. Une seule fraise droite peut tout faire en tournant ; sinon chaque étage prend une fraise à son diamètre, dans un parcours à part.

À la création, l'étape **Perçage** propose de **pointer les trous avant**, pour que le foret ne dévie pas en entrant, et d'**ébavurer l'entrée après**, avec un petit chanfrein. Ce sont des parcours comme les autres, rangés autour du perçage.

Quand le trou est profond, à partir de trois fois le diamètre du foret, MakerCraft règle le débourrage et raccourcit les plongées. Il prévient au-delà de sept fois, ou si la partie coupante est plus courte que le trou.

À la dernière étape, **Garder ces réglages** en fait un profil, « Trou fraisé M3 » par exemple. L'assistant le proposera pour le même type de trou au même diamètre. Dans une autre plaque, un trou traversant reste traversant.

Entre deux plongées, le foret sort du trou pour évacuer les copeaux (**débourrage**), ou recule un peu sur place (**brise-copeaux**). Les plongées peuvent raccourcir au fil du trou. **Pointe débouchante** ajoute la hauteur du cône, pour qu'un trou traversant ait son diamètre jusqu'en bas.

Avec une **fraise droite plus petite que le trou**, il n'y a plus de plongée : la fraise tourne dans chaque cercle (interpolation). Une ébauche par niveaux laisse un peu de matière sur le rayon (**Surépaisseur laissée**, 0,1 mm par défaut), puis une hélice de finition descend le long de la paroi jusqu'au fond. Un trou **fraisé** se fait alors dans le même parcours, avec la même fraise : donnez le diamètre en surface et l'angle de la tête (90° en général). Dans le cône, l'hélice de finition descend à petit pas (**Pas dans le cône**, 0,1 mm par tour) : une fraise droite y laisse de fines marches de cette hauteur. Une seule fraise plate de Ø 2 mm suffit ainsi pour une plaquette : trous, fraisures, gravure et découpe.

Pour que le foret ne dévie pas, faites avant un **Pointage** : 0,5 mm de profondeur, avec une pointe à graver, sur le même contour.

## Dresser une planche

Le parcours **Surfaçage** ne suit aucun calque : il balaie tout le brut et déborde de 13 mm autour. Rien ne doit dépasser du dessus ; tenez la planche par les côtés, avec des cales. Les autres parcours comptent leur profondeur depuis l'ancien dessus : refaites le zéro Z ensuite.

## Les hauteurs

Chaque parcours peut avoir sa hauteur de déplacement entre deux zones et sa hauteur de début de plongée, plus basses que celles du projet pour perdre moins de temps. Il commence et finit toujours à la hauteur de sécurité du projet.

## L'ordre d'usinage

Le panneau de gauche montre les parcours dans l'ordre où ils seront faits, rassemblés par outil. Faites glisser un parcours ou un groupe pour le déplacer. La case à gauche l'ignore sans le supprimer.

**Ordre conseillé** propose une gamme : perçages, poches et gravures, puis les découpes intérieures, et le contour extérieur en dernier, puisque la pièce se détache. À règles égales, il cherche le moins de changements d'outil. Chaque ligne dit pourquoi. Vous appliquez, ou vous gardez votre ordre.

Un même outil placé à deux endroits de la liste est monté deux fois.

Ctrl+Z annule le dernier changement de parcours, suppression comprise.

## Les ponts d'attache

À la dernière passe d'une découpe, la pièce n'est plus tenue : elle vibre, se soulève ou se coince contre la fraise. Un pont est un petit bout de matière laissé au fond de la saignée. La pièce reste en place jusqu'au bout, et on la détache ensuite à la scie fine ou au ciseau.

Cochez **Laisser des ponts** dans les réglages du parcours, ou utilisez **Ponts d'attache** dans le ruban. Ce choix n'existe que pour les découpes : contour extérieur, contour intérieur, sur le trait. Un contour extérieur en a d'office, à la taille conseillée pour votre plaque et votre fraise ; dès que vous changez une valeur, MakerCraft garde la vôtre.

La largeur est celle de la matière qui reste vraiment : la fraise se relève plus tôt pour tenir compte de son rayon. La hauteur se mesure depuis le dessous du brut. Pour une plaque de 3 mm et une fraise de 2 mm, le conseil est de 3 mm de large et 0,5 mm de haut.

MakerCraft place quatre ponts par contour, au milieu des côtés. Au-delà de quatre, les ponts en plus vont d'abord sur les grands côtés. L'assistant conseille un nombre et une taille d'après la matière, l'épaisseur, la fraise, la passe et la grandeur de la pièce, et dit pourquoi. Dites-lui si un double face retient aussi la pièce : il en faut alors moitié moins. Le nombre se règle toujours à la main. Vous pouvez aussi donner un espacement. Pour les choisir vous-même, travaillez dans la vue 2D :

- un clic sur le contour ajoute un pont ;
- un pont se déplace en le faisant glisser ;
- un clic puis la touche Suppr l'enlève.

**Replacer tout seuls** revient au placement automatique.

## Plusieurs copies sur la plaque

Dans l'onglet **Imbrication** du ruban, le bouton **Grille...** répète le dessin et tous ses parcours en colonnes et en rangées. Le dessin reste la pièce en bas à gauche : placez-le dans ce coin du brut avant de remplir. **Remplir la plaque** calcule le nombre de copies qui tiennent. Le plan des cases, sous les réglages, retire une copie d'un clic (une pièce ratée à refaire, un défaut du brut) ; un second clic la remet. La case du dessin, en bas à gauche, reste toujours.

L'écart entre deux pièces vaut le diamètre de la fraise du contour extérieur. Deux pièces voisines partagent alors le même trait de coupe, et la fraise n'y passe qu'une fois. Décochez **Écart selon l'outil** pour l'agrandir ; chaque pièce a dans ce cas son propre tour. Si des copies sortent du brut, un avertissement s'affiche.

Par défaut, chaque parcours est fait sur toutes les pièces avant de passer au suivant. Avec **Finir chaque pièce avant la suivante**, une pièce est terminée avant d'attaquer sa voisine, ce qui permet d'arrêter en route sans perdre les premières. Dans les deux cas, les copies n'ajoutent pas de changement d'outil.

Quand deux pièces sont proches, la fraise de l'une passe au ras des ponts de l'autre. MakerCraft la relève à cet endroit : les ponts de la voisine sont épargnés.

## Quand la cote n'y est pas

Une fraise marquée 3 mm en fait souvent 2,95. **Corriger la cote...** demande ce que vous vouliez et ce que vous mesurez au pied à coulisse, puis en déduit le diamètre réel. Il est gardé avec la fraise et sert à tous les parcours suivants. Il est oublié quand vous changez de fraise.

Pour une pièce qui doit être juste, faites d'abord l'ébauche, mesurez, corrigez, puis lancez la finition.

## Garder un parcours pour plus tard

**Enregistrer comme modèle** garde les réglages sans les contours. **Depuis un modèle** les recharge dans un autre projet ; il reste à choisir les contours.

## Avant de lancer

Les contours où la fraise n'entre pas sont dessinés en rouge : ils resteront pleins. L'étape **Usinage** liste les autres problèmes, et n'écrit pas le programme si un trajet passe dans une bride ou sort de la course.

Pour un premier essai, prenez une chute, peu de copies, et gardez la main près de l'arrêt d'urgence.
