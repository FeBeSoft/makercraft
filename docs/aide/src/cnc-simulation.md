# Simulation

L'étape Simulation montre ce que la fraise va enlever, avant d'envoyer quoi que ce soit à la machine. Elle relit le G-code que MakerCraft vient d'écrire : ce que vous voyez est bien ce qui partira.

## Ce qu'on regarde

- **La pièce usinée**, en 2D (vue de dessus) ou en 3D.
- **Les trajectoires**, cachées au départ pour laisser voir la matière. Le bouton *Trajectoires* du ruban les montre en 3D : c'est le chemin du centre de la fraise, clair en surface et foncé au fond. Autour d'un coin, elles passent donc à côté de la pièce.
- **Le rejeu** : lecture, pause, bloc par bloc, et un curseur pour aller à n'importe quel moment. La ligne de G-code en cours s'affiche en face, avec la position de l'outil.
- **Le code sous la vue 2D** : la ligne en cours reste visible en regardant la fraise avancer. Une case le cache.
- **L'arbre des parcours** : durée de chacun et part du total. Un clic y amène le rejeu, la case l'ignore.
- **La vue en coupe**, en X ou en Y : elle montre le fond des poches et ce qui reste entre deux passes. En 3D, la matière est retirée d'un côté de la ligne. Sur une plaque mince, les hauteurs du profil sont grossies ; le facteur est écrit à côté.
- **Le bilan** : volume enlevé, durée de chaque parcours, et deux alertes. Un *rapide dans la matière* veut dire qu'un déplacement en G0 traverse le brut : ne lancez pas ce programme. Une *passe à vide* coupe de l'air : c'est du temps perdu, pas un danger. La fenêtre d'écriture propose de l'accélérer.

## Avant d'aller à la machine

Le ruban de l'étape propose trois documents :

- **Fiche de gamme** (PDF A4) : brut, bridage, zéro, outils, parcours dans l'ordre, durée, points de vigilance. À imprimer et poser à côté de la machine.
- **Gabarit papier** à l'échelle 1, sur plusieurs feuilles A4 si besoin. Une ligne de 50 mm sert à vérifier que l'imprimante n'a pas réduit la page. La croix rouge marque le zéro pièce.
- **Contrôle du brut** : un petit `.nc` qui fait le tour du brut, broche arrêtée, à une hauteur de sécurité, avec une pause à chaque coin. On vérifie ainsi que le brut est bien là où MakerCraft le croit. Il contourne les brides déclarées, ou passe au-dessus si la place manque. Une bride oubliée dans le projet ne sera pas évitée.

## Limites

La simulation suppose une fraise parfaite qui ne fléchit pas, et une machine qui ne perd pas de pas. Elle ne remplace pas un premier essai sur une chute.
