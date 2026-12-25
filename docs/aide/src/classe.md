# En classe

MakerCraft a trois modes. En mode maker, tout est permis et rien ne parle de classe. Le mode prof donne les mêmes droits, avec la gestion de la classe en plus. Le mode élève simplifie le ruban, ne propose que les outils ouverts aux élèves (case « Élèves » de l'atelier Outils), verrouille les vitesses et garde la fiche machine en lecture seule.

Le choix se fait dans **Options > Mode d'utilisation**. L'interrupteur « Maker seulement » retire toute la partie prof et élèves de l'interface. Il est coché au départ : décochez-le pour choisir le mode prof ou élève.

## Poser le mot de passe

Sans mot de passe, chacun peut changer de mode. Avec un mot de passe, MakerCraft s'ouvre en mode élève sur ce poste, pour toutes les sessions Windows. Le bouton **Mode élève**, en haut à droite, permet au professeur de passer en mode prof ; le mode élève revient tout seul après dix minutes sans activité (durée réglable), sauf si un usinage est en cours.

Pour retrouver le mode maker sur un poste protégé, choisissez **Revenir en mode maker** dans le menu **Mode prof** ou dans **Options > Mode d'utilisation**, puis donnez le mot de passe. La protection est suspendue pour toutes les sessions Windows du poste, sans rien effacer. **Remettre la protection**, au même endroit dans les options, la rétablit avec le même mot de passe.

Après trois mots de passe refusés, il faut attendre avant de réessayer, et l'attente double à chaque échec.

Le réglage est rangé dans `C:\ProgramData\FeBe\MakerCraft\classe.json`. Le mot de passe n'y figure pas. Pour équiper toute une salle, la page **Mot de passe** de la fenêtre Ma classe enregistre ce fichier, à recopier sur les autres postes.

> **Mot de passe perdu.** Un administrateur du poste supprime `classe.json`, puis le professeur en pose un nouveau. L'ancien journal et l'ancienne liste d'élèves ne se lisent alors plus : ils étaient chiffrés avec le premier.

Cette protection vaut quand le professeur et les élèves ont chacun leur session Windows. Si tout le monde travaille dans la même, un élève qui connaît le dossier peut supprimer le fichier.

## La liste des élèves

Elle vient d'un fichier CSV avec quatre colonnes : session, nom, prénom, classe. Excel l'enregistre directement. MakerCraft reconnaît ensuite l'élève à son nom de session Windows.

La liste reste chiffrée sur le poste du professeur. On peut la montrer aux élèves pour qu'ils cochent leurs coéquipiers : les noms deviennent alors lisibles par toutes les sessions du poste.

## Remettre un travail

L'élève ouvre **Mode élève > Remettre mon travail**, donne un nom au projet, indique ses coéquipiers et envoie. Le projet part dans le dossier `Classe/Depots` du professeur, par un lien de partage « dépôt de fichiers » du Nuage ou par un dossier commun du réseau. Avec un lien de dépôt, il ne voit pas le travail des autres.

[Ranger ses projets dans le Nuage](classe-webdav.md) explique comment préparer cet espace.

## La file d'attente

Dans **Mode prof > Ma classe**, « Relever les dépôts » ajoute les nouveaux travaux à la file. Le professeur ouvre un projet, le vérifie, le valide ou le renvoie à reprendre, puis règle l'ordre de passage. MakerCraft additionne les temps d'usinage et le changement de pièce, et indique ce qui tient dans la séance.

Un élève peut aussi préparer un programme dans l'atelier Machines. Le bouton **Démarrer** demande alors le mot de passe du professeur, qui vaut pour ce seul lancement.

## Le journal et les données des élèves

Le journal note qui a remis, fait valider ou usiné quoi. Il est chiffré et se garde de façon glissante, trois ans d'origine, quatre au plus. Il s'exporte en CSV.

À la fin d'une séquence, « Effacer les données » retire le journal, la file et la liste d'une classe ou de toutes. Les projets rangés dans le Nuage restent en place, c'est au professeur de les supprimer.

MakerCraft n'envoie rien à son auteur. Les données restent sur le poste et dans l'espace choisi par le professeur.
