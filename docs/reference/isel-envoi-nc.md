# Envoi d'un .nc à une fraiseuse Isel (IMC4), sans Grbl

Lot 21, noyau Isel (t320 à t323). Code : `crates/ext/machine/src/isel/`. Machine visée :
Isel CPM 2018-TS, carte IMC4 V2.1, 19 200 bauds 8N1, adaptateur FTDI conseillé (DTECH DT-5011).

## Ce que comprend l'IMC4

Des trames ASCII `@0...` closes par CR, une réponse d'un caractère (`0` = bien fait). Un
déplacement est relatif et en impulsions : `@0A dx,v,dy,v,dz,v,0,v` (v en impulsions par
seconde). La réponse arrive à la fin du mouvement. Il n'y a ni G-code, ni coordonnées absolues,
ni file d'attente : MakerCraft envoie une trame, attend `0`, puis envoie la suivante.

## Traduction du G-code (`nc::translate`)

| G-code | IMC4 |
|---|---|
| G0 | `@0A` à la vitesse des rapides du profil (15 mm/s sur la CPM) |
| G1 | `@0A` à F (mm/min) converti en vitesse de trajectoire (imp/s), plafonné à l'avance maxi du profil (20 mm/s) |
| G2, G3 (plan XY, I J ou R) | segments `@0A`, écart à l'arc 0,01 mm au plus |
| G90, G91, G20, G21 | pris en compte (absolu, relatif, pouces, mm) |
| G53 avec G0 ou G1 | coordonnées machine, seulement si la position machine de l'origine pièce est connue |
| M3, M4 | broche en marche : `@0B2,1` sur la CPM |
| M5 | broche arrêtée : `@0B2,0` |
| M0, M1, M6 | pause, le commentaire qui précède est affiché ; l'opérateur relance |
| G4 P (secondes) | attente côté PC |
| M2, M30 | fin : la suite du fichier est ignorée ; broche arrêtée si elle tournait |
| G17, G40, G49, G54, G61, G64, G80, G91.1, G94, S, N, T | lus, sans effet |
| M7, M8, M9 | ignorés (pas de sortie arrosage réglée), signalés |
| `$...`, G10, G92, G28, G30, G38.x, G18, G19, G93, G95, autres | refusés : rien n'est envoyé |

Chaque cible est absolue (mm pièce), convertie en impulsions puis comparée à la position attendue :
les impulsions par mm décimales (99,5 par exemple) ne font pas dériver la position.

Un mouvement qui combine XY et Z est coupé en deux tant que l'interpolation 3D de l'IMC4 n'est
pas vérifiée : en descente XY puis Z, en montée Z puis XY. L'outil ne passe jamais plus bas que
ses deux extrémités ; une rampe devient une plongée verticale en bout de segment.

Avec la position machine de l'origine pièce, chaque cible est contrôlée contre les courses du
profil (CPM : X 0 à 200, Y -172 à 0 car inversé, Z -90 à 0 mm).

## Envoi (`runner::IselRun`)

- une trame à la fois, délai de réponse = durée estimée x 1,5 + 3 s ;
- toute réponse autre que `0` arrête l'envoi : broche coupée, position relue, code expliqué ;
- arrêt : 253, attente du `F` (500 ms), puis 255 aussitôt (sans lui la carte garde la fin du pas en
  suspens et répond 5 à tout, essais du 15/12/2026) ; sans `F`, séquence de Galaad (FF CR deux
  fois) ; puis broche coupée et `@0P` ;
- pause demandée : à la fin du pas en cours, jamais au milieu d'un mouvement ;
- journal : chaque octet émis (`S>`) ou reçu (`R<`), daté depuis l'ouverture du port.

## Depuis l'atelier Machines

La fenêtre « Fraiseuse Isel (carte IMC4) » (`apps/makercraft/src/ateliers/machines/isel.rs`) enchaîne
initialisation, zéro machine, zéro pièce, contrôle du programme et envoi, avec un émulateur. Elle garde
les trames échangées et les écrit à côté du `.nc`. Le zéro pièce est relevé par `@0P` : `Isel Jog`
n'est plus nécessaire avant l'envoi. Essayée sur l'émulateur seulement.

## En ligne de commande (`makercraft-send isel`)

1. Isel Jog : Connecter, Initialiser, Zéro machine, amener l'outil sur l'origine pièce, « XYZ 0 »
   (le compteur de la carte repart de zéro sur l'origine pièce), noter la ligne MACHINE de chaque
   axe, puis Déconnecter.
2. `makercraft-send isel --essai piece.nc` : trames affichées, rien n'est envoyé.
3. `makercraft-send isel --port COM7 --origine X,Y,Z piece.nc` : position lue (`@0P`), programme
   traduit et résumé (trames, durée, encombrement), puis « go » + Entrée pour lancer.
   « p » + Entrée : pause en fin de pas ; Entrée : reprise ; « stop » + Entrée ou Ctrl-C : arrêt.
4. Le journal des trames est écrit à côté du .nc (`piece.trames-AAAA-MM-JJ_HHhMMmSS.txt`, heure
   UTC), avec l'adaptateur (fabricant, produit, VID:PID) en en-tête.

## À vérifier sur la machine (premiers essais à petits pas, vitesse réduite)

- la vitesse donnée à chaque axe dans `@0A` est-elle la vitesse de trajectoire (interpolation) ?
- l'IMC4 interpole-t-il XY+Z (mode 3D) ? Si oui, la coupe des rampes pourra être levée ;
- course Z, à mesurer sans martyr.
