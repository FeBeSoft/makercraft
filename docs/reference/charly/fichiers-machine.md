# Les fichiers machine des Charly Robot

*14 décembre 2026*


## Pourquoi cet article

Beaucoup de collèges et de lycées ont encore une Charly Robot au fond de l'atelier. La mécanique tient le coup, c'est le poste qui coince : GPilote date de 2008, il lui faut un port série et un Windows d'une autre époque. Pour piloter ces machines avec un logiciel actuel, il faut d'abord savoir ce que GPilote connaît d'elles.

Bonne nouvelle, tout tient dans quelques petits fichiers rangés dans le dossier Pilote. On y lit la course des axes, le pas des vis, le nombre de pas par tour moteur et les vitesses. Cet article décrit ces fichiers pour les quinze modèles fournis sur le CD CharlyGraal.

## Où sont les fichiers et comment ils s'articulent

Après installation, tout se trouve dans le dossier Pilote de GPilote. Le fichier Charlyro.cfg désigne la machine en service et renvoie vers son fichier .fpr. Autour de lui gravitent des fichiers qui portent le même nom de base avec une autre extension.

| Extension | Ce qu'il décrit | Format |
| --- | --- | --- |
| .fpr | le robot : axes, courses, vis, vitesses | binaire |
| .fp1 ou .fp9 | les réglages de la carte de commande | binaire |
| .spa | la commande de la broche | texte |
| .fpt | le poste (port COM, options) | binaire |
| .fpu | les préférences d'usinage | binaire |

Le .fpt et le .fpu changent d'un poste à l'autre et ne disent rien de la mécanique. Pour décrire une machine, le .fpr, le .fp1 (ou .fp9) et le .spa suffisent. Détail qui surprendra : la vitesse de la liaison série n'apparaît dans aucun de ces fichiers.

## Le format .fpr champ par champ

Un .fpr fait quelques centaines d'octets. Mis à part le nom, toutes les valeurs sont des nombres sur 4 octets rangés dans l'ordre Intel (little-endian), la plupart en virgule flottante.

| Position | Contenu |
| --- | --- |
| 0x00 | nom de la machine, 48 octets complétés par des zéros |
| 0x30 | famille : 3 pour CRA et STR400, 4 pour CN300, CRM et STR, 11 pour minifraiseuse et rack, 0 ou 1 pour CN400 |
| 0x3C | valeur encore inconnue, entre 1800 et 12000 |
| 0x84 | bloc de l'axe X |
| 0xD8 | bloc de l'axe Y |
| 0x12C | bloc de l'axe Z |
| 0x180 | six blocs d'axes supplémentaires |

Chaque bloc d'axe suit le même plan, compté depuis son début.

| Décalage | Contenu |
| --- | --- |
| +0x00 | drapeau (136 en général, 152 sur le 4e axe de certaines machines) |
| +0x04 | pas de la vis, en mm |
| +0x08 | points par tour moteur |
| +0x0C | course, en mm |
| +0x10 | sens, -1 sur tous les fichiers vus |
| +0x14 | vitesse maximale, en mm/min |
| +0x18 | valeur inconnue (1000 ou 1200) |
| +0x1C | pour Y et Z, course utile, soit la course moins 2 mm |

Le nombre de pas par millimètre se calcule en divisant les points par tour par le pas de vis. Sur une CRA4, 400 points pour une vis de 5 mm donnent 80 pas/mm.

## Les .fp1, .fp9 et .spa

Le .fp1 (ou .fp9 selon la carte) décrit les réglages de la commande numérique. On y trouve un bloc de 0x78 octets par axe à partir de la position 0x6C. Le pas de vis, les points par tour et la course y reviennent, accompagnés de deux valeurs de 10000 et 20000 qui ressemblent fort à une vitesse et une accélération en Hz, d'un coefficient de 1,3 et de quelques nombres (-1, 4000, -1333) dont le sens reste à trouver. Le fichier de la CRA4 type 3 déclare neuf axes.

Petite surprise au passage, les .fp1 des CRA4 types 1 et 2 portent l'en-tête « CN400 ». Une CRA4 de cette période peut donc avoir une carte CN400 ou une CNR, selon les rétrofits qu'elle a connus. Mieux vaut regarder la carte avant de tirer des conclusions.

Le .spa s'ouvre avec le Bloc-notes. Il indique sur quelle sortie la broche est branchée : la sortie 4 pour les CRA et la STR400, la sortie 1 pour la CN300, la CRM et la STR. L'ancienne CN400 à bandeau fonctionne autrement, avec une impulsion sur la sortie 1 pour démarrer la broche et une autre sur la sortie 2 pour l'arrêter.

## Les quinze modèles

Les valeurs sont données dans l'ordre X / Y / Z. Une seule valeur veut dire qu'elle vaut pour les trois axes.

| Machine | Courses (mm) | Vis (mm) | Points par tour | Pas par mm | Vitesse max (mm/min) |
| --- | --- | --- | --- | --- | --- |
| CRA2 types 1 et 2 | 600 / 375 / 90 | 5 | 400 | 80 | 3000 |
| CRA2 type 3 | 600 / 420 / 100 | 5 | 400 | 80 | 3000 |
| CRA4 type 1 | 310 / 250 / 90 | 5 | 400 | 80 | 3000 |
| CRA4 types 2 et 3 | 300 / 210 / 100 | 5 | 400 | 80 | 3000 |
| STR400 | 600 / 420 / 100 | 5 | 400 | 80 | 3000 |
| CN300 | 1021 / 511 / 266 | 5 | 400 / 400 / 16384 | 80 / 80 / 3276,8 | 3000 / 15000 / 15000 |
| CRM | 500 / 500 / 150 | 25 / 25 / 5 | 24576 / 24576 / 8192 | 983,04 / 983,04 / 1638,4 | 20000 / 20000 / 10000 |
| STR | 500 / 500 / 150 | 25 / 25 / 5 | 24576 / 24576 / 8192 | 983,04 / 983,04 / 1638,4 | 20000 / 20000 / 6000 |
| CN400 bandeau 1 | 300 / 210 / 100 | 5 | 400 | 80 | 3000 |
| CN400 bandeau 2 | 501 / 501 / 71 | 5 | 4000 | 800 | 3750 |
| Minifraiseuse 1 et 2 | 200 / 240 / 115 | 4 | 400 | 100 | 1800 / 1800 / 900 |
| Rack V4V5 | 540 / 750 / 175 | 5 | 400 | 80 | 1800 / 1800 / 900 |

La CRA4 type 3 reprend exactement la type 2, avec en plus le drapeau du 4e axe. La CN300, la CRM et la STR ont elles aussi ce 4e axe déclaré. Les mêmes valeurs existent dans un fichier lisible par un programme, [profils-charly.toml](https://github.com/FeBeSoft/makercraft/blob/main/docs/reference/charly/profils-charly.toml), sur GitHub.

## Ce qui reste à confirmer

Tout ce qui précède vient de la lecture des fichiers de données du CD et des libellés affichés dans les écrans de paramètres de GPilote. Rien n'a été mesuré sur une vraie machine. Quelques champs gardent leur mystère : la valeur placée en 0x3C, le second champ de vitesse des blocs d'axes, le rôle exact des drapeaux et une partie des nombres du .fp1.

L'article s'en tient volontairement au format des fichiers de configuration. Il ne dit rien de la façon dont GPilote dialogue avec la machine sur la liaison série, et il ne reproduit aucun morceau du logiciel.

Si vous avez une Charly en état de marche, vous pouvez nous aider. Une course mesurée au réglet, une photo de la carte de commande ou un .fpr modifié à la main par un ancien utilisateur permettraient de lever les derniers doutes. Écrivez à [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr?subject=Charly%20Robot).
