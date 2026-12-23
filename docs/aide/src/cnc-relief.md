# Relief

Un relief se sculpte dans l'épaisseur du brut : un médaillon, une coupelle, une photo en creux, le dessus d'une pièce 3D. Il se crée à l'étape **Dessin**, avec le bouton **Relief**.

## Choisir la forme

**Formes** part des contours fermés du dessin. Le dôme monte du bord au milieu de chaque forme, le bord arrondi et le biseau travaillent sur la largeur donnée, le profil plat garde des bords droits.

**Image** lit la clarté : le clair en haut, ou le sombre si vous le demandez. Une photo donne la lumière et non le volume, d'où des visages souvent aplatis. Une carte de profondeur, claire devant et sombre derrière, rend bien mieux. MakerCraft ne la calcule pas : elle se prépare dans un autre logiciel et s'ouvre ici comme une image.

**Couleurs** ramène l'image à quelques teintes et donne une hauteur à chacune. Un logo ou une carte en niveaux s'y prête bien.

**Pièce 3D** reprend le STEP ou le STL du projet, vu du dessus. Une seule face s'usine : ce qui est caché sous un surplomb reste plein.

Le lissage efface les pixels et les marches. Un millimètre suffit souvent.

## Le placer dans la matière

En relief, la forme sort du fond et la matière autour est gardée, dégagée sur une bande, ou retirée partout. En creux, la forme s'enfonce dans la plaque. Donnez à la bande au moins le diamètre de la fraise, sinon le pied du relief ne peut pas être atteint.

Si le projet a déjà un relief, le nouveau peut le remplacer, garder le plus haut des deux, se poser dessus ou creuser dedans.

## Usiner

Deux parcours sont créés. L'ébauche dégage la matière par niveaux avec une fraise droite et laisse 0,3 mm. La finition balaie la surface en lignes, de préférence avec une fraise boule. L'écart entre les lignes règle l'état de surface : l'assistant affiche la hauteur des crêtes qui restent. Diviser l'écart par deux double le temps.

Un parcours sans contour coché usine tout le relief. Cocher un contour fermé limite le travail à cette zone, pratique pour reprendre un détail avec une fraise plus fine.

Regardez toujours le résultat à l'étape **Simulation** : un détail plus étroit que la fraise n'y apparaît pas. Vérifiez aussi que la partie coupante et la queue de l'outil passent à la profondeur demandée.

Le menu du bouton **Relief** exporte aussi le résultat en STL.
