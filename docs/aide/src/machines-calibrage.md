# Calibrage

Chaque procédure s'ouvre dans sa fenêtre, mesure la machine et garde le résultat avec sa date. Sans machine sous la main, l'émulateur permet de toutes les essayer : il a une table un peu penchée et une cale carrée de 50 mm percée d'un trou.

## Le zéro table

Il se prend au coin avant gauche du martyr et permet à MakerCraft de savoir où se trouve la broche par rapport à la table. Deux étapes : X et Y d'abord, au laser croix ou à la pointe de l'outil, puis Z à la cale.

Il vaut pour la séance seulement. Une alarme, un arrêt ou une coupure du câble l'efface.

Ensuite, la broche peut aller voir les trois autres coins, 5 mm au-dessus du martyr. Un coin décalé signale un martyr posé de travers ou un défaut d'équerrage. Commencez par le coin le plus proche.

## Le test des entrées

Actionnez chaque contact à la main et regardez son voyant. Un voyant qui reste éteint : fil coupé ou contact mal branché. Un voyant toujours allumé : contact inversé, à corriger avec `$5` pour les fins de course et `$6` pour la sonde.

## Le laser et l'outil

Le laser croix est fixé à côté de la broche. La machine perce une petite croix, vous amenez le laser dessus, et MakerCraft retient l'écart. Ne regardez jamais le faisceau ni son reflet.

## Les pas par millimètre

Demandez 100 mm, mesurez ce que l'axe a vraiment parcouru, et MakerCraft calcule le bon réglage. Il l'écrit dans la carte quand vous terminez. Le zéro table est à refaire ensuite.

## L'équerrage

La machine perce les quatre coins d'un rectangle et son centre. Vous mesurez les côtés et les deux diagonales. Si elles diffèrent, X et Y ne sont pas d'équerre.

Un petit défaut est corrigé dans chaque programme au moment de l'envoi, sans toucher au fichier. Au-delà de 2 mm sur 100, il faut régler le portique.

## La planéité du martyr

Cinq hauteurs, aux coins et au centre, à la sonde ou à la cale. MakerCraft sépare ce qui est une pente, qu'il suit à l'envoi, et ce qui est un creux ou une bosse, qu'il faut surfacer.

L'interrupteur « Corrections appliquées d'office », dans la fiche de la machine, coupe ces deux corrections. Un programme en pouces ou en coordonnées relatives part sans elles, et la console le dit.

## La sonde

Avant le premier palpage d'une séance, touchez l'outil avec la sonde, pince reliée. Tant que MakerCraft n'a pas vu ce contact, il refuse de descendre.

« Refaire le Z » sert après un changement d'outil : X et Y ne bougent pas. « Zéro à la sonde », dans l'onglet Accueil, cherche le dessus de la pièce, un bord, le coin avant gauche ou le centre d'un trou.

Si l'outil ne touche rien, la carte se met en alarme et la procédure s'arrête. La position n'est pas perdue : déverrouillez, remontez l'outil et recommencez.

## La broche

Un comparateur fixé à la broche, que l'on tourne à la main, dit si elle est droite. MakerCraft note la mesure ; le réglage se fait avec des cales.

## Le jeu à l'inversion

Quand un axe change de sens, il ne repart pas tout de suite : c'est le jeu de la vis. Avec un comparateur sur la table, avancez de 5 mm, mettez-le à zéro, avancez encore de 1 mm, puis revenez de 1 mm. L'écart lu est le jeu.

Grbl ne le compense pas. Au-delà de 0,1 mm, les cercles deviennent ovales ; resserrez l'écrou de la vis avant de toucher aux réglages. Pour des trous mieux placés, la fenêtre d'écriture du .nc propose d'aborder les plongées toujours du même côté.

## Les réglages Grbl

Tous les réglages de la carte ont leur propre écran, voir [Réglages Grbl, entretien et journal](machines-reglages.md).
