# Storing projects in the Nuage

The Nuage at apps.education.fr is the online storage offered to staff of French state schools. It runs on Nextcloud. It can act as a shared folder for MakerCraft: projects, students' hand-ins, templates. For that you need a password reserved for MakerCraft, different from the one for your account. Allow ten minutes, once per computer.

The names in bold on the Nuage side are those of its French screens.

## 1. Open the Nuage

Sign in to your Nuage. Its address starts with `nuage` followed by two digits, for example `nuage04.apps.education.fr`. Write that number down, you will need it later; in what follows, replace `XX` with yours.

## 2. Create an app password

1. Click your avatar, then **Paramètres personnels** (personal settings) and **Sécurité** (security).
2. At the bottom, under **Appareils et sessions** (devices and sessions), type `MakerCraft - ` followed by the name of the computer.
3. Click **Créer un nouveau mot de passe d'application** (create a new app password).

The password is shown only once. Don't send it to anyone. Don't photograph the QR code either: it contains the password.

## 3. Copy the WebDAV address

In **Fichiers** (files), open **Paramètres des fichiers** (files settings), at the bottom left. The address looks like `https://nuageXX.apps.education.fr/remote.php/dav/files/identifiant/`. The last part is your user name.

## 4. Create the folder

At the root of your files, create a folder called `MakerCraft`. MakerCraft will add what it needs inside.

## 5. Fill in MakerCraft

Open **File > My storage space**, step **Connexion** (connection). Choose the online space, then paste the address, the user name and the app password. **Test the connection** checks everything and prepares the subfolders.

Windows keeps the password in your account's Credential Manager. No MakerCraft file contains it.

This page also exists in a printable version: the **Instructions to print** button, in the same place.

## Removing access

Has a computer been stolen, lent or replaced? Under **Sécurité**, remove that computer's `MakerCraft - ` line: its password stops working, and the one for your account doesn't change. On the computer itself, Windows Credential Manager lets you delete the `MakerCraft/nuageXX` line.

## If it doesn't work

| What is displayed | What to check |
|---|---|
| Erreur 401 (error 401) | The user name is not the email address; use the one in the WebDAV address |
| Erreur 404 (error 404) | The Nuage number, or the `MakerCraft` folder is missing |
| No answer | The school network may be blocking access: try from another network |
