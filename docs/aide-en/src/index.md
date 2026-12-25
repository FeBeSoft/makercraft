# MakerCraft help

MakerCraft is a free digital workshop (GPL-3.0) for Windows 10 / 11: you draw, prepare the toolpaths and control the machine, all in one program. This help goes with the 0.4.1 beta test version. It is written as the versions come out: missing pages will arrive with the next ones.

## Choosing the language

MakerCraft opens in the language of Windows, or in English if there is no translation. You can change it at the bottom left of the opening screen, or in **Options > General**, Interface tab, with the **Language** setting.

A language is a plain text file (TSV), opened with Excel or any editor. To add one, copy `langues/modele.tsv` under the code of the language (`de.tsv`, `es.tsv`...), fill in the last column and leave the words between braces as they are. Lines left empty are shown in English. The names of the supplied tools, the PDF sheets and the labels follow the chosen language too; names you typed yourself stay as they are.

Is your language missing? We are looking for volunteers: see [Translating MakerCraft](traduire.md).

## Getting started

MakerCraft opens on a screen with your recent projects, an empty project and the templates. You can bring it back from the File menu, and turn it off in Options, General.

Begin with the built-in emulator, without a real machine: it answers like a Grbl board and lets you try everything safely. Only connect the real machine once you are comfortable, and always keep the emergency stop within reach.

The **F1** key and the **Help** menu open the page for the current screen. In the assistants, the light bulb at the top right of each step gives a short hint and leads to the same help. It can also be read online at [makercraft.fe-be.fr/en/aide](https://makercraft.fe-be.fr/en/aide/).

## The workshops

- **CNC workshop**: 2.5D milling, from drawing to G-code. You choose the machine and the stock, draw or import (DXF, DWG), create the [toolpaths](cnc-parcours.md) (cut-out, pocket, drilling, engraving), check them in simulation, then machine the part.
- **Machines workshop**: the sheet of each machine, its control (axes, jogging, spindle, sending a program), the guided table zero and the calibration results.
- **Tools workshop**: the cutter store, each with its T number (the one in the G-code) and its label, [receiving a tool](outils-reception.md), the [tool sheet](outils-fiche.md) and breakages, [accessories](outils-accessoires.md) (collets, nuts, clamps...), [stock and orders](outils-stock.md) and [statistics](outils-statistiques.md).

## Your feedback

This is a pre-release: your comments move the software forward. Write in the [GitHub discussions](https://github.com/FeBeSoft/makercraft/discussions), open an [issue](https://github.com/FeBeSoft/makercraft/issues/new/choose) for a bug, or send an email to [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr). English is welcome.

The project's site: [makercraft.fe-be.fr/en](https://makercraft.fe-be.fr/en/).
