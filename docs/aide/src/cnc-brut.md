# Brut

Le brut est la plaque ou le bloc posé sur la machine, avant usinage. Mesurez-le vraiment : une épaisseur fausse de 1 mm, c'est une découpe qui ne traverse pas ou une table abîmée.

## Taille, matière et zéro

Entrez la longueur, la largeur et l'épaisseur, ou utilisez **Ajuster au dessin** dans le ruban, qui prend l'encombrement du dessin et 10 mm autour. La matière décide des vitesses proposées. Pour un bois, donnez aussi le sens du fil : les détails fins cassent quand ils sont en travers.

Le zéro pièce peut se prendre sur neuf points du brut. En Z, il est sur le dessus, ou sur le martyr si le dessus n'est pas régulier. Dans ce second cas, l'épaisseur saisie doit être la vraie.

**Brut sur la table** dit où vous l'avez posé. C'est ce qui permet de savoir si la pièce sort des courses, ou si une zone fixe se trouve dans le passage.

La vue 3D montre la table, le martyr, le brut et les brides. La 3018 a sa vraie table à rainures en T ; les autres machines ont un plateau uni. Le groupe **Montrer** du ruban retire ce qui gêne la vue, sans rien changer au projet : table, martyr, brut, brides et dessin se masquent chacun à part, en 2D comme en 3D. Aux autres étapes, tout reste visible.

## Tenir le brut

**Ajouter une bride...** place d'un coup plusieurs brides, vis ou serre-joints. Mesurez ce qui est monté : la hauteur protège la fraise, mais aussi l'écrou de la pince, plus large qu'elle. Le jeu s'ajoute tout autour.

Pour une vis, choisissez la tête : fraisée, lamée ou dépassante, puis la taille. **Du bord en X** et **Du bord en Y** la placent à la même distance des quatre coins, 7,5 mm au départ. La zone rouge est celle où la fraise n'a pas le droit d'aller : la bride et son jeu.

La fraise ne traverse une bride qu'au-dessus de sa hauteur. Si un parcours passe dedans, le programme n'est pas écrit.

**Double face sous le brut** se combine avec les brides. Gardez des ponts d'attache sur les découpes : la surface collée diminue au fil de l'usinage. **Cales dessous** tient compte de l'épaisseur des cales entre le martyr et le brut.

## Changer de bridage en cours de route

À l'étape Parcours, **Arrêter la machine et attendre** met une pause avant le parcours choisi, avec une consigne qui s'affichera au pupitre. On peut y ajouter une bride et en retirer une autre. Posez la nouvelle avant d'enlever l'ancienne, pour que la pièce reste toujours tenue.

## Plusieurs montages, ou les deux faces

**Ajouter un montage** sert à usiner le dessous, ou à tenir la pièce autrement. Chaque montage a son brut, son zéro, ses brides et son programme. Pour un retournement, le dessin reste vu du premier côté et MakerCraft retourne le programme.

La précision dépend du repérage : reprenez le même bord de référence, ou percez deux trous de repérage au premier montage.

## Vérifier que le brut est plat

**Contrôler avant d'usiner** demande la hauteur relevée en plusieurs points. Faites le zéro Z au premier avec une feuille de papier, puis descendez au même frottement sur les autres. MakerCraft donne l'écart, et dit s'il faut caler, resserrer ou surfacer. Une gravure de 0,3 mm ne pardonne pas une plaque bombée de 0,5 mm.

## Un nid pour une série

**Creuser une empreinte du brut** écrit un programme qui creuse la place du brut dans le martyr. Chaque pièce de la série se pose dans l'empreinte, sans refaire le zéro X Y. Vérifiez avant qu'aucune vis du martyr ne se trouve dessous.
