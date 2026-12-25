# Aide de MakerCraft

MakerCraft est un atelier numérique libre (GPL-3.0) pour Windows 10 / 11 : on y dessine, on prépare les parcours d'usinage et on pilote la machine, dans un seul logiciel. Cette aide accompagne la version test 0.4.1 bêta 20261225. Elle s'écrit au fil des versions : les pages manquantes arrivent avec les prochaines.

## Choisir la langue

MakerCraft s'ouvre dans la langue de Windows, ou en anglais si elle n'est pas traduite. Pour en changer : la liste en bas à gauche de l'écran d'ouverture, ou le réglage **Langue** dans **Options > Général**, onglet Interface.

Votre langue manque ? Une traduction est un simple fichier texte, et nous cherchons des volontaires : voir [Traduire MakerCraft](traduire.md).

## Bien démarrer

MakerCraft s'ouvre sur un écran avec les projets récents, un projet vide et les modèles. Il revient par le menu Fichier, et se coupe dans Options, Général.

Commencez avec l'émulateur intégré, sans machine réelle : il répond comme une carte Grbl et permet de tout essayer sans risque. Ne branchez la vraie machine qu'une fois à l'aise, et gardez toujours l'arrêt d'urgence à portée de main.

La touche **F1** et le menu **Aide** ouvrent la page qui correspond à l'écran en cours. Dans les assistants, l'ampoule en haut à droite de chaque étape donne une aide courte et renvoie ici. Cette aide se lit en ligne, sur [makercraft.fe-be.fr/aide](https://makercraft.fe-be.fr/aide/). Si un dossier `aide` se trouve à côté de `makercraft.exe`, MakerCraft l'ouvre en priorité, sans connexion.

## Les ateliers

- **Atelier CNC** : fraisage 2,5D, du dessin au G-code. On choisit la machine et le brut, on dessine ou on importe (DXF, DWG), on crée les [parcours](cnc-parcours.md) (découpe, poche, perçage, gravure), on vérifie en simulation, puis on usine.
- **Atelier Machines** : la fiche de chaque machine, le pilotage (axes, déplacement manuel, broche, envoi d'un programme), le zéro table guidé et les résultats de calibrage.
- **Atelier Outils** : le magasin des fraises, chacune avec son numéro T (celui du G-code) et son étiquette, la [réception d'un outil](outils-reception.md), la [fiche outil](outils-fiche.md) et la casse, les [accessoires](outils-accessoires.md) (pinces, écrous, brides...), le [stock et les achats](outils-stock.md) et les [statistiques](outils-statistiques.md).

## Vos retours

C'est une préversion : vos remarques font avancer le logiciel. Écrivez dans les [discussions GitHub](https://github.com/FeBeSoft/makercraft/discussions), ouvrez une [issue](https://github.com/FeBeSoft/makercraft/issues/new/choose) pour un bug, ou envoyez un mail à [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr).

Le site du projet : [makercraft.fe-be.fr](https://makercraft.fe-be.fr/).
