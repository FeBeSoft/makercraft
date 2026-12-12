# Fiche outil et étiquette

La liste de gauche montre les outils du magasin : numéro T, nom, exemplaires neufs et utilisables, barre d'usure. Le champ du haut cherche dans les noms, les références et les fournisseurs. La coche **Affichage compact**, sous la liste, réduit la fiche.

Le numéro T est celui du G-code. Il ne change jamais et n'est jamais redonné, même quand l'outil n'est plus réapprovisionné.

## Ce que dit la fiche

L'onglet **Généralités** donne les exemplaires par état (neuf, en service, usé, rebut), l'usure probable de l'exemplaire en service et les renseignements d'achat. L'usure compare le temps de coupe noté depuis le montage à la durée de vie estimée de la fiche : c'est une indication, regardez l'arête avant de décider.

L'onglet **Paramètres d'usinage** propose les conditions de coupe par matière pour la machine choisie. L'onglet **Historique** liste les derniers mouvements.

L'interrupteur *Accessible / Réservé* dit si l'outil pourra être proposé aux élèves quand l'atelier Tutorat existera.

## Casse ou remplacement

**Casse...** enregistre une casse ou un remplacement. La cause choisie alimente les [statistiques](outils-statistiques.md). Si le nombre de neufs passe sous le seuil, l'outil rejoint la [liste d'achat](outils-stock.md). **Monter un neuf**, dans le ruban, met en service un exemplaire neuf.

## Fiche PDF et étiquette

**Fiche PDF** et **Étiquette** ouvrent un aperçu en plein écran. *Imprimer* envoie le document à l'imprimante par défaut, *Enregistrer...* en garde une copie, *Fermer* efface le fichier temporaire s'il n'a pas servi (réglable dans les Options). La fiche n'imprime que les cotes connues de la banque d'outils.

L'étiquette mesure 50 x 25 mm. Imprimez-la à 100 %, sans ajustement à la page : le numéro T doit rester lisible sur la boîte. Le QR code reprend le numéro, le nom et les cotes ; il se retire dans les Options.

## Adapter les modèles

Les documents viennent de modèles [Typst](https://typst.app) : `fiche-outil.typ`, `etiquette.typ` et `fiche-accessoire.typ`. Dans **Options > Assistants et documents > Fiches et documents** :

1. Choisissez un **dossier des modèles**.
2. Cliquez sur **Copier les modèles livrés**. Un fichier déjà présent n'est pas touché.
3. Modifiez les fichiers avec un éditeur de texte. MakerCraft les prend dès l'aperçu suivant.

Un modèle modifié apparaît dans la même page avec le bouton **Revenir au modèle d'origine**. Votre version est alors gardée à côté, avec l'extension `.ancien`.

Pour une autre taille d'étiquette, changez la ligne `#set page(width: 50mm, height: 25mm, ...)` et les positions qui suivent.
