# Usinage

Dernière étape avant la machine : relire les contrôles, puis écrire le programme.

**Écrire le .nc...** ouvre une fenêtre en trois temps. On choisit ce qui sera écrit, on lit les remarques, puis on coche la liste à vérifier devant la machine.

## Ce qui sera écrit

Un parcours décoché reste dans le projet, il n'est simplement pas usiné cette fois. C'est pratique pour refaire une seule opération.

Avec plusieurs outils, deux possibilités. **Un fichier par outil** laisse refaire le zéro Z après chaque changement. **Un seul fichier, avec une pause M0** convient si c'est MakerCraft qui envoie le programme : il laisse bouger la machine et refaire le Z pendant la pause. Avec un autre logiciel d'envoi, Grbl refuse de bouger, et toutes les fraises doivent alors sortir de la même longueur.

**Passes dans le vide** accélère la fraise là où tout est déjà enlevé. Laissez l'avance de coupe si un doute existe sur la taille réelle du brut.

**Courbes** écrit de vrais arcs (G2 / G3), ou de petits segments si votre logiciel d'envoi lit mal les arcs. La **finesse des segments** va de 0,01 à 0,1 mm : plus elle est large, plus le fichier est court. Ce choix est retenu pour chaque machine, comme l'unité du programme.

Le nom de fichier proposé n'a pas d'accents, car certains écrans et cartes SD les lisent mal. Vous pouvez en taper un autre.

Pour une Isel, une Charly Robot ou une commande industrielle, voir [Autres commandes numériques](cnc-formats.md).

## Essayer sans risque

| Comment le jouer | À quoi ça sert |
|---|---|
| Sur la pièce | L'usinage normal |
| À vide, au-dessus | Broche arrêtée, tout le programme passe plus haut : on voit si ça passe entre les brides |
| Dans une mousse | Une plaque de polystyrène extrudé est fixée sur le brut : on contrôle la forme et les cotes |

Faites un passage à vide pour toute nouvelle matière, nouvelle fraise ou avance jamais essayée.

## Les remarques

Les contrôles comparent le programme à la machine, au brut posé sur la table, aux brides, au martyr et à la banque d'outils. Chaque remarque dit quoi changer.

- **Pourrait abîmer la machine**, avec un panneau d'arrêt : le programme n'est pas écrit. La fraise sortirait de la course, toucherait la table ou une bride.
- **À corriger** : un élève ne peut pas continuer sans son professeur. Hors mode élève, une case dit que vous assumez. Une pièce détourée sans pont en fait partie, même petite.
- **À lire** : une vitesse loin de la valeur conseillée, une chute qui se détache. Une case confirme que c'est lu.

Ils ne voient pas ce qui n'est pas déclaré dans le projet. Une bride oubliée à l'écran reste une bride sur la table.

## Juste avant de démarrer

La liste rappelle les gestes : brut qui ne bouge pas quand on le pousse, longueur de fraise, zéro pris avec cet outil, lunettes, cheveux attachés, une main près de l'arrêt. Elle nomme aussi le danger de la matière et la classe d'aspirateur.

**Vers Machines** charge ensuite le programme dans l'atelier Machines. Rien ne bouge avant que vous appuyiez sur Démarrer.
