# Réglages Grbl, entretien et journal

## Réglages Grbl

L'onglet **Réglages** de l'atelier Machines lit les réglages de la carte (la commande `$$`) et les affiche avec leur nom en français et une courte explication : pas par mm, vitesses et accélérations maximales, courses, sens des moteurs, fins de course...

- **Lire** relit la carte.
- Un clic sur une valeur permet de la modifier ; elle est envoyée à la carte (`$n=valeur`) et notée au journal.
- **Sauver** enregistre tous les réglages dans un fichier texte. Faites-le **avant toute modification** : c'est votre retour arrière.
- **Restaurer** renvoie à la carte les réglages d'un fichier, après confirmation.

MakerCraft compare aussi les réglages avec la fiche de la machine (courses, vitesse de broche maximale) et signale les écarts. Un écart n'est pas forcément une erreur, mais il explique souvent une alarme ou une pièce mal placée.

## Entretien

L'onglet **Entretien et journal** compte les heures de broche, à partir des programmes menés à terme. Il rappelle les soins courants :

| Soin | Tous les |
|---|---|
| Dépoussiérer la machine | 10 h ou 14 jours |
| Nettoyer les pinces | 10 h ou 30 jours |
| Graisser les guidages et les vis | 20 h ou 30 jours |
| Vérifier les serrages | 50 h ou 90 jours |
| Remplacer les pinces | 500 h ou 900 jours |

Le bouton **Fait** remet le compteur d'un soin à zéro. Ces durées sont des repères pour une petite machine de loisir : celles du fabricant de votre machine passent avant.

## Journal

Le journal garde les usinages (fichier, durée, outils), les alarmes, les calibrages, les réglages modifiés, les soins faits et les bilans. Un filtre n'affiche qu'un genre d'entrée, et le journal s'exporte en texte.

Après chaque programme terminé, MakerCraft propose un **bilan** : Réussi, Brûlé, Effiloché, Fondu, Outil cassé, Cote fausse ou Autre problème, avec une note libre. Pour savoir quoi changer après un résultat raté, voyez [Résultat raté : que changer ?](cnc-resultat-rate.md).

## Corrections pendant l'usinage

Pendant l'envoi d'un programme, la carte du programme propose des corrections en direct : avance et broche par pas de 10 %, rapides à 25, 50 ou 100 %. Elles ne modifient pas le fichier, et le journal les note avec l'usinage.
