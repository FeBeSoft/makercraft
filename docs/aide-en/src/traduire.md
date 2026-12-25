# Translating MakerCraft

MakerCraft speaks French and English. Another language is just a text file, no coding needed. This page explains how to fill it in and try it. To tell us your language or ask a question, use the [call for translators](https://github.com/FeBeSoft/makercraft/discussions/23) on GitHub.

There are close to 4,900 texts, about 30,000 words. You can go bit by bit: anything not translated is shown in English.

## Getting started

1. Open the `langues` folder, next to `makercraft.exe`.
2. Copy `modele.tsv` and name the copy after the code of your language: `es.tsv` for Spanish, `de.tsv` for German, `pt-BR.tsv` for Brazilian Portuguese.
3. Put the copy in `%APPDATA%\FeBe\MakerCraft\langues` (create the `langues` folder if it is not there). It stays there when you change version.
4. Fill in the first four lines, then the last column.

Do not edit `modele.tsv` itself: MakerCraft ignores it.

## The first four lines

Keep the French word before the colon and change what comes after it.

| Line | What to write |
|---|---|
| `# langue :` | the name of the language, in that language: Español, Deutsch |
| `# auteur :` | your name or nickname. It is shown under the language setting |
| `# pluriel :` | the plural rule, see below |
| `# decimale :` | the decimal sign, `,` or `.` |

## Filling in the table

The columns are separated by tabs: context, French, English, translation. Write only in the last one. The French text is used to find the entry: if you change it, the line stops working.

- **Words in braces.** `{nom}` or `{n}` are replaced by a value. Keep them exactly as they are, in whatever order suits your language. If one is missing, the line is skipped.
- **`\n`** is a line break. Keep it.
- **Context.** When the first column is filled in, it tells you which meaning of the word is used. `banque` marks the name of a tool, material or machine supplied with the program.
- **Length.** Buttons have little room. Stay close to the length of the English text when you can.
- **Safety.** For messages about stopping, the spindle or machine moves, be exact rather than elegant. If in doubt, leave the cell empty: the English text will be shown.

## Plurals

Lines with the context `pluriel` hold several forms separated by a bar: `{n} tool|{n} tools`. How many depends on the rule chosen at the top of the file.

| Rule | Forms | Languages |
|---|---|---|
| `aucun` | 1 | Turkish, Hungarian, Japanese |
| `un` | 2 | German, Spanish, Italian, Dutch |
| `zero-un` | 2 | Brazilian Portuguese |
| `slave` | 3 | Russian, Ukrainian |
| `polonais` | 3 | Polish |
| `tcheque` | 3 | Czech, Slovak |

## Which program to use

A text editor such as Notepad++ works very well. Save as UTF-8.

In a spreadsheet, import the file with tab as the separator and every column set to Text. Otherwise it may change numbers or read a text as a formula. In Excel, save as "Unicode Text", then change the `.txt` extension to `.tsv`.

## Trying it

Close MakerCraft and start it again. Choose your language in **Options > General**, Interface tab, then **Apply**. If some lines were skipped, MakerCraft tells you how many, which one comes first and why.

The help only exists in French and English: in any other language, F1 opens the English help.

## Sending your work

Attach the file, in a zip, to the [call for translators](https://github.com/FeBeSoft/makercraft/discussions/23), or send it to [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr). A partial translation is welcome. It will be distributed with MakerCraft under the same free license (GPL-3.0), with your name or nickname.
