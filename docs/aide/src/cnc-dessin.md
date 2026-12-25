# Dessin

On trace ici les contours que la fraise suivra. Un contour est un calque : mettez les perçages sur l'un, la découpe sur un autre, et chaque parcours prendra le sien. Dans la liste des contours, glissez un nom ou sa pastille de couleur pour changer l'ordre ; il est gardé avec le projet.

Lancez une commande depuis le ruban, puis cliquez les points dans la vue ou tapez leurs valeurs. La ligne sous la vue dit toujours ce que la commande attend. Pendant qu'elle tourne, cette zone d'aide montre la page de la commande.

## Donner des points et des valeurs

| Ce qu'on tape | Ce que ça donne |
|---|---|
| `40,25` | Le point X 40, Y 25 |
| `@30,0` | 30 mm à droite du point précédent |
| `50` | 50 mm dans la direction de la souris |
| `W/2` | La moitié de la largeur du brut ; `H` est sa hauteur |

Entrée valide ou termine, Échap abandonne. Un clic droit montre les options de la commande. F8 bloque les traits à l'horizontale et à la verticale.

## Importer et exporter

À l'import d'un DXF, d'un DWG, d'un SVG ou d'un STL, une fenêtre montre le fichier posé sur le brut avant de l'ajouter. Vérifiez d'abord les dimensions affichées : un dessin vingt-cinq fois trop petit ou trop grand vient d'une confusion entre pouces et millimètres, et se corrige avec l'unité ou l'échelle. On y choisit aussi les contours à prendre, la place sur le brut, et la largeur des petits trous à refermer. Vos derniers choix sont gardés pour chaque format.

Un **STL** est une pièce en volume. Choisissez son sens de pose, puis la hauteur où tirer le contour : MakerCraft trace la coupe de la pièce à cette hauteur, prête à être usinée.

L'export passe par la même fenêtre, avec les contours à garder. En PDF, on fixe la page et l'échelle ; à l'échelle 1, la feuille imprimée sert de gabarit.

La carte **Vérification** signale les contours ouverts, les bouts qui se croisent, les traits en double et ceux que deux objets partagent. *Voir* place le défaut au centre de la vue, *Réparer* corrige ce qui peut l'être sans choix de votre part ; Ctrl+Z annule.

## Choisir et transformer

Un clic choisit un objet, un rectangle glissé en choisit plusieurs. Le cadre orange déplace, met à l'échelle et tourne. Avec Maj, il travaille depuis le centre, ou par pas de 15°. Entrée ouvre les cotes de la sélection. Elles se mesurent depuis le milieu ; le petit carré à neuf points change ce repère. Un cercle a son centre, son rayon et son diamètre : changer l'un change l'autre.

Les coins d'un rectangle se règlent aussi dans **Propriétés** : droits, arrondis ou chanfreinés. Le chanfrein se donne en X et Y, ou en X et angle ; **Symétrique** garde X et Y égaux. Pour une autre forme fermée, le rayon se change si tous ses arrondis sont pareils.

Un double clic sur un outil du ruban le garde en main : il recommence jusqu'à Échap. Les commandes qui ouvrent une fenêtre (texte, étoile, bride, parcours...) la rouvrent après chaque validation, jusqu'à **Annuler**.

## Importer et vérifier

**Importer** lit le DXF, le DWG, le SVG et le `.c2d` de Carbide Create. Une pièce STEP s'affiche en 3D. **Vérifier les tracés** cherche ensuite ce qui ferait refuser un parcours : contour presque fermé, trait en double, croisement.

Une **image de fond** se décalque ou se vectorise. Donnez sa largeur réelle ; elle n'est jamais usinée.

# Les commandes

## Ligne {#line}

Cliquez le départ, puis chaque point suivant. **Clore** referme sur le premier point, ce qui est nécessaire pour une poche ou une découpe. Entrée termine en laissant le tracé ouvert.

Des lignes séparées qui se touchent marchent, mais une polyligne se modifie plus facilement.

## Polyligne {#pline}

Une suite de segments et d'arcs qui forme un seul objet. L'option **Arc** passe aux arcs, **Clore** ferme le contour. À préférer aux lignes pour une forme à découper.

## Rectangle {#rectang}

Cliquez un coin, puis le coin opposé, ou tapez `@80,40` pour 80 mm par 40. Le menu du bouton propose les coins chanfreinés et arrondis ; la distance ou le rayon se règle dans la barre sous la vue, avant ou pendant le tracé, puis deux clics suffisent.

Un coin intérieur ne peut pas être plus vif que le rayon de la fraise.

## Cercle {#circle}

Le centre, puis le rayon ou le diamètre. Pour percer, mettez les cercles sur un contour à eux, au diamètre du trou fini. Le menu propose aussi deux points, trois points, et les cercles tangents à des tracés existants.

## Arc {#arc}

Par trois points, le plus simple : départ, un point du passage, fin. Les autres façons du menu partent du centre, de l'angle ou de la corde. Le sens va de gauche à droite dans le nom : « Départ, centre, fin ».

## Ellipse {#ellipse}

Le centre, l'extrémité du premier axe, puis la demi-longueur du second. **Arc d'ellipse** demande en plus l'angle de début et de fin.

## Polygone {#polygon}

Le nombre de côtés, le centre, puis le rayon. **Inscrit** : les sommets sont sur le cercle. **Circonscrit** : ce sont les côtés qui le touchent, le rayon est alors la moitié du surplat, comme pour un écrou.

## Point {#point}

Un point sert de repère, par exemple pour un perçage ou pour s'accrocher dessus. **Plusieurs points** continue jusqu'à Entrée.

## Spline {#spline}

Une courbe lisse qui passe par les points cliqués. Entrée termine, **Clore** referme. Peu de points bien placés donnent une courbe plus propre que beaucoup de points serrés.

## Déplacer {#move}

Choisissez les objets, Entrée, puis un point de base et son arrivée. Le point de base peut être n'importe où : un coin de la pièce rend le placement exact. `@10,0` déplace de 10 mm à droite.

## Copier {#copy}

Comme Déplacer, mais l'original reste. La commande continue : chaque clic pose une copie de plus, Entrée termine. Pour des copies régulières, prenez plutôt Réseau.

## Rotation {#rotate}

Les objets, le centre de rotation, puis l'angle. Un angle positif tourne dans le sens inverse des aiguilles d'une montre. **Référence** aligne sur une direction existante sans connaître l'angle.

## Miroir {#mirror}

Les objets, puis deux points qui forment l'axe. La commande demande ensuite s'il faut effacer l'original. Pour retourner sur place sans choisir d'axe, prenez **Retourner** dans le menu du bouton.

## Décaler {#offset}

La distance, l'objet, puis le côté. Une copie parallèle apparaît à cette distance.

Inutile de décaler du rayon de la fraise : les parcours extérieur et intérieur le font déjà.

## Raccord {#fillet}

Arrondit un angle. Réglez d'abord **Rayon**, puis cliquez les deux côtés. Avec un rayon nul, deux traits qui ne se touchent pas sont prolongés jusqu'à leur croisement. **Polyligne** arrondit tous les angles d'un coup.

Dans un angle rentrant, choisissez un rayon un peu plus grand que celui de la fraise : elle tourne sans s'arrêter.

## Chanfrein {#chamfer}

Coupe un angle en biais, dans le plan du dessin. Réglez **Distance**, puis cliquez les deux côtés. Pour abattre l'arête du dessus de la pièce, c'est un parcours Chanfrein qu'il faut.

## Échelle {#scale}

Les objets, le point qui ne bouge pas, puis le facteur : 2 double, 0,5 réduit de moitié. **Référence** calcule le facteur à partir d'une longueur existante et de celle que vous voulez.

## Ajuster {#trim}

Enlève la partie d'un trait qui dépasse d'un autre. Cliquez du côté à supprimer. Avec Maj, la commande prolonge au lieu de couper.

## Prolonger {#extend}

Allonge un trait jusqu'au prochain tracé rencontré. Cliquez près du bout à prolonger. Avec Maj, la commande ajuste.

## Couper {#break}

Ouvre un tracé entre deux points. Le clic qui choisit l'objet compte comme premier point ; l'option **Premier point** permet d'en indiquer un plus précis.

## Joindre {#join}

Réunit des traits bout à bout en un seul objet. Les extrémités doivent se toucher. S'il reste un petit jour, **Réparer** le ferme jusqu'à 0,05 mm.

## Décomposer {#explode}

Sépare une polyligne, un réseau ou un bloc en objets simples. Un réseau décomposé ne se règle plus dans Propriétés.

## Réseau {#array}

Répète la sélection en rangées et colonnes, ou autour d'un centre. Choisissez les objets avant de lancer la commande : le réseau est créé aussitôt, et son nombre et son pas se règlent dans Propriétés.

Pour répéter une pièce avec tous ses parcours, prenez la grille de l'étape Imbrication.

## Caler {#align}

Pose un objet contre un autre. Donnez un point de l'objet, puis sa place. Une deuxième paire de points le fait aussi tourner. La mise à l'échelle est proposée à la fin.

## Étirer {#stretch}

Déplace un bout de la forme et allonge le reste. Tracez une fenêtre **de droite à gauche** autour des sommets à déplacer, Entrée, puis le déplacement. C'est la façon de changer la longueur d'une pièce sans toucher à ses extrémités.

## Modifier une polyligne {#pedit}

Ferme ou ouvre une polyligne, lui joint des traits voisins, la lisse, ou modifie ses sommets un par un. Un clic droit sur une poignée fait la même chose pour un sommet.

## Diviser {#divide}

Pose des points à intervalles égaux sur un tracé, d'après un nombre de parts. Utile pour des perçages régulièrement répartis. Le tracé lui-même n'est pas coupé.

## Jalonner {#measure}

Pose un point tous les N millimètres, en partant du bout le plus proche du clic. Le dernier intervalle peut être plus court.

## Allonger {#lengthen}

Change la longueur d'un trait ou d'un arc, en ajoutant une valeur, en pourcentage ou en donnant la longueur totale. Cliquez près du bout à modifier.

## Inverser le sens {#reverse}

Change le sens de parcours d'un tracé. Sur une ligne ouverte, c'est ce qui échange la gauche et la droite de l'outil.

## Raccord lisse {#blend}

Relie deux tracés par une courbe sans angle. Cliquez près des bouts à relier.

## Doublons {#overkill}

Supprime les traits superposés. Un contour en double se fait usiner deux fois ; à lancer après un import qui vient d'un autre logiciel.

## Effacer {#erase}

Choisissez les objets, puis Entrée. La touche Suppr fait la même chose sur une sélection.

## Construction {#xline}

Des lignes sans fin qui servent de repères. Elles vont sur le contour Construction, jamais usiné. **Horizontale** et **Verticale** évitent de donner un second point. Une demi-droite part d'un point et ne va que d'un côté.

## Cote {#dim}

Affiche une dimension sur le contour Cotes, jamais usiné. Cliquez les deux points, ou l'objet pour un rayon, un diamètre ou un angle, puis la place du texte.

## Contraintes {#constraint}

Une contrainte garde une propriété vraie quand le dessin change : deux traits restent parallèles, un trou reste centré. **Automatiques** déduit celles qui sont déjà respectées. Une **cote pilotante** change la forme quand on change sa valeur.

## Mesurer {#dist}

Donne la distance, l'aire ou le périmètre. Rien n'est ajouté au dessin, le résultat s'affiche sous la vue.
