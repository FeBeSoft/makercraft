# Résultat raté : que changer ?

Après un usinage, l'atelier Machines propose un bilan d'un clic. Si le résultat n'est pas « Réussi », voici où chercher. Ne changez qu'un réglage à la fois, et refaites l'essai sur une chute.

| Ce que vous voyez | Cause probable | Ce qu'on touche en premier |
|---|---|---|
| **Bords brûlés**, traces noires, odeur | La fraise frotte au lieu de couper : copeaux trop fins | Augmenter l'avance, ou baisser la vitesse de broche. Vérifier que la fraise coupe encore. |
| **Plastique fondu**, copeaux collés | Même cause, le plastique la supporte encore moins | Avance plus forte, vitesse plus basse, fraise à une seule dent si possible, passes moins profondes. |
| **Bords effilochés** (bois, contreplaqué) | Fibres arrachées en surface ou au fond | Fraise bien affûtée, sens de coupe en avalant, une passe de finition légère. Fraise à coupe descendante pour le dessus d'un contreplaqué. |
| **Éclats, déchirures** | Trop de matière enlevée d'un coup, ou outil émoussé | Passe moins profonde, avance un peu plus faible, outil neuf. |
| **Outil cassé** | Effort trop fort, souvent en plongée ou dans un angle | Passe moins profonde, plongée plus lente ou en rampe, fraise plus courte dépassant moins de la pince. |
| **Petite pièce arrachée** en fin de découpe | Rien ne la tient quand le dernier passage la libère | Ajouter des ponts, ou les rendre plus épais. Fixer la plaque plus près de la pièce. |
| **Cote fausse de tout un diamètre** | Mauvais côté de correction | Voir [Correction de rayon](cnc-correction-rayon.md). |
| **Cote fausse de quelques dixièmes** | Diamètre d'outil inexact, flexion, jeu de la machine | Mesurer la fraise, ajouter une passe de finition, calibrer les pas par mm dans l'atelier Machines. |
| **Marches au fond d'une poche** | Z0 pris à un endroit pas plan, ou brut voilé | Surfacer le brut ou le martyr, refaire le Z. |
| **Décalage en cours de route** | La machine a perdu des pas | Baisser l'avance ou les rapides, vérifier les courroies et les serrages. Le journal de la machine garde les alarmes. |

## Avant de changer les réglages

- Regardez la simulation : un rapide qui traverse la matière ou une passe trop profonde y sont signalés.
- Vérifiez que l'outil choisi dans MakerCraft est bien celui qui est dans la broche.
- Notez ce que vous changez dans le bilan : le journal de la machine le garde, et on retrouve vite le réglage qui a marché.
