# Autres commandes numériques

Le programme se règle dans la fenêtre d'écriture, à la ligne **Format**. Le choix est retenu pour la machine. Seul le format Grbl a déjà usiné des pièces : pour les autres, commencez par un passage à vide, broche arrêtée, une main sur l'arrêt.

| Format | Pour quelle machine |
|---|---|
| Grbl (.nc) | 3018 et la plupart des petites fraiseuses à carte Arduino |
| ISO réglable | Une commande industrielle : numéros de lignes, changeur T M6, unité de G4, M2 ou M30, d'après sa notice |
| NCP Isel | Les logiciels Isel, Remote et ProNC |
| GPilote (.iso, ou .pcb avec l'Interface Charly) | Les Charly Robot, avec le bouton **Pour GPilote...** |

## Programme en pouces

La ligne **Unité du programme** choisit entre les millimètres (G21) et les pouces (G20), pour Grbl et l'ISO réglable. Le choix est retenu pour la machine et ne dépend pas de l'affichage : vous pouvez travailler en pouces à l'écran et garder un programme en millimètres. NCP, GPilote et la carte IMC4 restent en millimètres. Un premier programme en pouces s'essaie à vide, broche arrêtée.

L'affichage se règle dans **Options > Général**, à la ligne **Unités d'affichage**. En pouces, un champ accepte aussi `1/8`, `1 1/2`, ou une valeur avec son unité comme `3mm`.

## Fraiseuse Isel à carte IMC4

Cette carte ne lit pas de G-code. L'atelier Machines la pilote par une fenêtre à part, **Fraiseuse Isel** : MakerCraft traduit le `.nc` et l'envoie déplacement par déplacement.

Commencez avec l'émulateur, proposé dans la liste des ports, pour voir le déroulement sans machine. Ensuite, dans l'ordre :

1. **Initialiser**, après avoir fermé tout autre logiciel qui parle à la machine.
2. **Zéro machine** : les trois axes vont chercher leurs contacts. Dégagez la table et remontez l'outil avant de cliquer.
3. Amenez l'outil sur l'origine de la pièce, puis **Zéro pièce ici**.
4. **Ouvrir .nc...**, lisez les remarques, cochez la vérification et démarrez.

La touche **Échap** arrête le mouvement et la broche. Après un arrêt, la position est relue sur la carte. Une descente en biais se fait en deux temps, d'abord à plat puis vers le bas : la carte ne garantit pas les deux ensemble.

Si une cote sort fausse, vérifiez les impulsions par millimètre dans **Régler la machine** avec un déplacement de 50 mm mesuré à la règle.

## Charly Robot, avec GPilote

**Pour GPilote...** écrit un fichier `.iso`, ou `.pcb` si l'Interface Charly est installée. Dans GPilote, chargez-le d'abord en mode **Test sans robot** et regardez la simulation. L'épaisseur du brut s'y saisit à la main, sauf si vous avez choisi Z0 sur le martyr : elle est alors déjà comptée, et il faut saisir 0.

Le `.pcb` a été écrit d'après deux fichiers d'exemple. Préférez l'`.iso` si GPilote l'accepte.

## Reprendre d'anciens fichiers de Charly

MakerCraft ne lit pas ces fichiers lui-même : il les confie à l'Interface Charly, un programme séparé et gratuit qui s'installe depuis **Options > Machines** (version 0.2 ou plus récente). Sans elle, la ligne du menu reste grisée.

**Importer > Charly Robot** ouvre alors trois sortes de fichiers :

- `.cao` : le dessin, avec ses calques et ses textes devenus des contours ;
- `.fao` : le trajet de l'outil, comme un dessin que vous pouvez réutiliser. Les anciens fichiers de 1999 se lisent aussi ;
- `.pcb` : le programme de GPilote, montré de la même façon.

Le trajet importé suit le centre de la fraise. Pour refaire la pièce, partez du `.cao` quand vous l'avez : vous choisirez votre outil et vos passes.
