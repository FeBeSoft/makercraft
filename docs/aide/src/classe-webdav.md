# Ranger ses projets dans le Nuage

Le Nuage apps.education.fr peut servir de dossier commun à MakerCraft : projets, dépôts des élèves, modèles. Il faut pour cela un mot de passe réservé à MakerCraft, différent de celui de votre compte. Comptez dix minutes, une seule fois par poste.

## 1. Ouvrir le Nuage

Connectez-vous à votre Nuage. Son adresse commence par `nuage` suivi de deux chiffres, par exemple `nuage04.apps.education.fr`. Notez ce numéro, il sert plus loin ; dans la suite, remplacez `XX` par le vôtre.

## 2. Créer un mot de passe d'application

1. Cliquez sur votre avatar, puis **Paramètres personnels** et **Sécurité**.
2. En bas, dans **Appareils et sessions**, écrivez `MakerCraft - ` suivi du nom du poste.
3. Cliquez sur **Créer un nouveau mot de passe d'application**.

Le mot de passe ne s'affiche qu'une fois. Ne l'envoyez à personne. Ne photographiez pas non plus le QR code : il le contient.

## 3. Relever l'adresse WebDAV

Dans **Fichiers**, ouvrez les **Paramètres des fichiers**, en bas à gauche. L'adresse ressemble à `https://nuageXX.apps.education.fr/remote.php/dav/files/identifiant/`. La dernière partie est votre identifiant.

## 4. Créer le dossier

À la racine de vos fichiers, créez un dossier `MakerCraft`. MakerCraft y ajoutera ce dont il a besoin.

## 5. Remplir MakerCraft

Ouvrez **Fichier > Mon espace de rangement**, étape **Connexion**. Choisissez l'espace en ligne, puis collez l'adresse, l'identifiant et le mot de passe d'application. **Tester la connexion** vérifie le tout et prépare les sous-dossiers.

Windows garde le mot de passe dans le Gestionnaire d'identification de votre session. Aucun fichier de MakerCraft ne le contient.

Cette page existe aussi en version imprimable : bouton **Mode d'emploi à imprimer**, au même endroit.

## Arrêter l'accès

Un poste volé, prêté ou remplacé ? Dans **Sécurité**, retirez la ligne `MakerCraft - ` du poste : son mot de passe ne marche plus, celui de votre compte ne change pas. Sur le poste lui-même, le Gestionnaire d'identification de Windows permet d'effacer la ligne `MakerCraft/nuageXX`.

## Si ça ne marche pas

| Ce qui s'affiche | Ce qu'il faut vérifier |
|---|---|
| Erreur 401 | L'identifiant n'est pas l'adresse mail ; reprenez celui de l'adresse WebDAV |
| Erreur 404 | Le numéro du Nuage, ou le dossier `MakerCraft` absent |
| Pas de réponse | Le réseau du collège bloque peut-être l'accès : essayez depuis un autre réseau |
