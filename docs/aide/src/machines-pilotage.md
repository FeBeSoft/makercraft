# Pilotage

Cet écran commande la machine : connexion, déplacements à la main, zéro pièce, envoi du programme.

L'arrêt à l'écran est un arrêt **logiciel**. Si l'ordinateur ou le câble lâche, il ne marche plus. Ayez toujours sous la main l'arrêt d'urgence, ou à défaut l'interrupteur de l'alimentation.

## Se connecter

Choisissez le port, puis connectez. Le port **émulateur** remplace la machine : tout s'essaie sans rien brancher.

Après une alarme, la machine refuse de bouger. **Déverrouiller** la libère, mais sa position n'est plus sûre : refaites le zéro.

## Déplacer à la main

Les flèches avancent d'un pas à chaque clic. Prenez de grands pas loin de la pièce, puis 0,1 et 0,01 mm pour finir. Un clic droit sur un pas change sa valeur. Tant que le zéro n'est pas valable, un grand déplacement demande une validation.

## Le zéro pièce

Amenez la pointe de l'outil sur le point choisi à l'étape Brut, et validez X et Y. Pour Z, glissez une cale ou une feuille de papier sous l'outil, descendez par petits pas jusqu'au frottement, puis validez. L'épaisseur de la cale est déduite.

Après un changement d'outil, seul le Z est à refaire.

## Lancer et surveiller

**Ouvrir un .nc...** charge un programme, sauf s'il vient déjà de l'étape Usinage. **Démarrer** l'envoie ligne par ligne. Pendant l'usinage, vous pouvez corriger l'avance, les rapides et la broche, en pourcentage. Une fraise qui crie demande souvent moins de rotation, pas moins d'avance.

La fenêtre **Machine en direct** garde la position, l'avancement et l'arrêt visibles pendant que vous travaillez dans un autre atelier.

## Reprendre un programme arrêté

**Reprendre à...** repart d'une ligne choisie. Avant de continuer, MakerCraft relit tout ce qui précède pour retrouver la position, l'avance et la rotation. **Début de la passe** remonte au dernier déplacement rapide, ce qui évite une marque sur la pièce.

Lisez la phrase qui décrit ce que la machine va faire. Un arrêt en plein mouvement peut avoir fait perdre des pas : vérifiez le zéro pièce avant de repartir.

## La caméra

L'image d'une caméra s'affiche à côté de la vue 3D, avec **3D + cam.** Les onglets **Caméra** et **3D + cam.** sont toujours actifs : la première fois, ils proposent les caméras branchées sur le poste, et le choix est gardé pour cette machine. Il se change dans la fiche de la machine :

- une **caméra USB** branchée sur le poste, dans la liste du bouton **Caméra USB** ;
- une caméra du réseau, par son adresse. Un vieux téléphone avec une application de caméra IP convient, ou une carte ESP32-CAM. Celles qui demandent un mot de passe ne sont pas prises en charge.

MakerCraft n'enregistre aucune image. La caméra USB s'arrête quelques secondes après que vous avez quitté la vue, et son voyant s'éteint. Si elle ne s'ouvre pas, fermez les autres applications qui s'en servent.


L'image a un peu de retard. Elle ne remplace pas une présence près de la machine.
