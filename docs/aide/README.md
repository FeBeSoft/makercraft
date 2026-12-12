# Aide de MakerCraft (sources)

Livre [mdBook](https://rust-lang.github.io/mdBook/) : `mdbook build docs/aide` produit le HTML dans
`docs/aide/book/` (non suivi par git). `cargo xtask paquet` le compile et le place dans le zip de
la version, sous `aide/`, à côté de `makercraft.exe`. Le même livre est publié sur
https://makercraft.fe-be.fr/aide/.

L'application ouvre l'aide avec F1 ou le menu Aide, sur la rubrique de l'écran en cours
(`apps/makercraft/src/aide.rs`, table `TOPICS` : identifiant de rubrique vers page du livre).
Si le dossier `aide/` manque, elle ouvre la même page sur le site.

Pour ajouter une rubrique : écrire la page dans `src/`, la citer dans `SUMMARY.md`, puis faire
pointer son identifiant vers elle dans `TOPICS`.

## À rédiger

- Synchronisation (Nextcloud, OneDrive...) : ajouter `~*.mkc` aux fichiers ignorés ; ce sont les
  copies automatiques posées à côté des projets (voir `apps/makercraft/src/reprise.rs`).
