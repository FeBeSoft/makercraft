# Usiner une pièce 3D

Une pièce dessinée dans SolidCraft ou un autre logiciel de CAO contient déjà toutes ses cotes. MakerCraft les relit et propose les parcours, au lieu de tout redessiner à plat.

## Ouvrir la pièce

**Ouvrir** crée un projet à la taille de la pièce, à partir d'un STEP ou d'un modèle SolidCraft (.sc). **Importer** la place dans le projet en cours, STL compris. Un fichier .sc se lit grâce à l'aperçu 3D que SolidCraft y range à l'enregistrement. S'il manque, enregistrez de nouveau le modèle ou exportez-le en STEP.

## Relire les usinages

Le bouton **Pièce 3D** de l'étape Parcours, ou le menu **Importer** de l'étape Dessin, ouvre la fenêtre.

Choisissez d'abord la face du dessus. La pièce se retourne ou se couche, et la liste se refait. Le brut prend la taille de la pièce avec une marge, ou reste celui du projet.

La liste donne ensuite chaque usinage avec sa profondeur, son type de parcours et un outil de la banque :

- le tour de la pièce, avec des ponts ;
- les poches, y compris celles qui débouchent sur un bord ;
- les trous, percés au foret s'il y en a un au bon diamètre, sinon à la fraise. Un trou lamé donne deux lignes ;
- les ajours, les chanfreins réguliers et les fraisures, si la banque a une fraise au bon angle.

Décochez ce que vous préférez faire autrement et changez l'outil si besoin. **Créer** pose un contour par usinage et ajoute les parcours dans l'ordre conseillé.

## Ce qui reste à voir

MakerCraft signale ce que cette méthode ne sait pas faire : surfaces en pente ou arrondies, à finir avec un [relief](cnc-relief.md), et formes tournées vers le bas, à usiner pièce retournée. Un chanfrein sur un seul bord n'est pas repris non plus.

Les angles rentrants gardent le rayon de la fraise. Un STL grossier donne des trous à facettes : préférez le STEP.

Contrôlez les profondeurs dans l'arbre des parcours, puis le résultat à l'étape **Simulation**.
