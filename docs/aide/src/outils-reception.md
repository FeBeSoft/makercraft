# Réception d'un outil

L'assistant s'ouvre depuis l'atelier Outils, bouton **Nouvel outil**. Il crée la fiche de l'outil, le range au magasin avec son numéro T (celui du G-code) et prépare sa fiche imprimable. La fenêtre se déplace à la souris ; l'appli reste floutée derrière tant qu'il est ouvert (réglable dans **Options > Assistants et documents**).

L'ampoule en haut à droite de chaque étape ouvre une bulle d'aide qui renvoie ici.

## Les étapes

Les étapes inutiles ne s'affichent pas : sans achat, il n'y a ni IA ni étape « Référence et achat ».

1. **Type d'outil.** L'interrupteur *Achat / Déjà en stock* choisit la nature. Un achat se décrit avec les cotes du catalogue ; un outil déjà en stock se mesure au pied à coulisse (c'est le cas quand on remplit le magasin la première fois). Pour un achat, un second interrupteur active le préremplissage par l'IA. La forme se choisit dans la liste ; si elle manque, *Outil non répertorié ? Le suggérer...* prépare un message pour l'équipe MakerCraft. On peut joindre une photo (fichier ou glisser-déposer).
2. **Préremplir par IA.** Glissez le lien de la page du fournisseur (fichier .url ou raccourci) ou collez-le. Si une requête directe est réglée dans les Options, le bouton *Lancer la requête* interroge le service. Sinon, copiez la consigne, collez-la dans votre IA, puis recollez sa réponse (ou glissez-la en fichier texte).
3. **Dimensions.** Les champs dépendent de la forme. Le dessin coté reprend les codes des champs (D1, L1, R1...) ; le champ en cours de saisie est en orange.
4. **Référence et achat.** Fournisseur choisi dans la liste des achats (*Ajouter...* en tête de liste pour un nouveau), prix unitaire TTC (HT si l'option est cochée, avec le taux de TVA), quantité reçue. Le catalogue en ligne MakerCraft viendra plus tard.
5. **Montage et stock.** La pince ER11 est préconisée d'après le Ø de queue. Si elle manque au magasin, l'assistant propose de l'ajouter à la liste d'achat. On règle aussi les exemplaires neufs, en service et le seuil de réapprovisionnement.
6. **Vérification.** Résumé, numéro T attribué et numéro personnel facultatif (celui gravé ou noté sur la boîte, par exemple). *Prévisualiser* ouvre la fiche PDF en plein écran : *Enregistrer...* la garde, *Imprimer* l'envoie à l'imprimante, *Fermer* l'efface.

## La table des formes

Les formes et leurs cotes viennent du fichier `formes.toml` de l'assistant. Elle n'est pas affichée dans MakerCraft ; la voici pour ceux qui veulent proposer une forme.

| Code | Cote | Unité |
|------|------|-------|
| D1 | Ø de coupe | mm |
| D2 | Ø de queue | mm |
| D3 | Ø de pointe | mm |
| L1 | Longueur totale | mm |
| L2 | Longueur de coupe | mm |
| R1 | Rayon de bout | mm |
| A | Angle de pointe | ° |
| Z | Nombre de dents | |

| Forme | Cotes saisies | Remarque |
|-------|---------------|----------|
| Fraise plate | D1, L2, L1, D2, Z | |
| Fraise boule | D1, L2, L1, D2, Z | R1 = D1 / 2, calculé |
| Fraise torique | D1, R1, L2, L1, D2, Z | R1 au plus D1 / 2 |
| Fraise en V (chanfrein) | A, D1, D3, L2, L1, D2, Z | |
| Pointe à graver | A, D3, L1, D2, Z | D3 plus petit que D2 |
| Foret | D1, A, L2, L1, D2 | |
| Foret à lamer | D1, L2, L1, D2, Z | |
| Fraise de forme | D1, L2, L1, D2, Z | |

Chaque forme peut porter des règles (par exemple L2 plus petite que L1) : le bouton *Suivant* reste grisé et le message s'affiche tant qu'une règle n'est pas respectée.

## Importer une bibliothèque {#bibliotheque}

**Importer une bibliothèque**, dans le ruban de l'atelier Outils, lit les outils préparés dans un autre logiciel : une bibliothèque Fusion (`.tools` ou `.json`) ou Vectric (`.vtdb`). Les groupes sont gardés, et le nom du groupe s'ajoute à celui de l'outil. Le fichier d'origine n'est jamais modifié.

Vous cochez les outils à prendre. Ils rejoignent vos outils personnels ; si vous les avez dans l'atelier, une case leur ouvre une fiche au magasin avec un exemplaire neuf. Les outils de tournage et les palpeurs sont laissés de côté.

L'étape *Valeurs de coupe* est facultative. Un fichier préparé pour une grosse machine donne des avances beaucoup trop fortes pour une 3018 : sans ces valeurs, MakerCraft fait son propre calcul.

## La fiche PDF

La fiche est produite par un modèle qu'on peut adapter : voir [Fiche outil et étiquette](outils-fiche.md#adapter-les-modèles). Le format du papier, l'enregistrement automatique à la réception, le nom du fichier et le QR code se règlent dans **Options > Assistants et documents > Fiches et documents**.
