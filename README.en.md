<p align="center"><img src="images/icone.png" alt="MakerCraft" width="112"></p>

<p align="center"><b>From drawing to machined part, in one free and open-source program.</b><br><a href="README.md">Lire cette page en français</a></p>

<p align="center"><img src="images/cnc-parcours.png" alt="CNC workshop, toolpaths for small plates on a sheet" width="900"></p>

MakerCraft prepares and runs milling jobs on small CNC routers. Draw or import a part, create the toolpaths with a wizard, simulate, then start the machine. It is made for makers and for technology classes. The interface, the help and the PDF sheets are in English or French, in millimetres or inches.

**[Download the 0.4.1 beta](https://github.com/FeBeSoft/makercraft/releases/tag/v0.4.1-beta.20261225)** | [Website](https://makercraft.fe-be.fr/en/) | [Help](https://makercraft.fe-be.fr/en/aide/) | [Release notes](docs/versions/v0.4.1-beta.20261225.md#english) | [Changelog](CHANGELOG.md) | [Discussions](https://github.com/FeBeSoft/makercraft/discussions)

> The software works from end to end, from drawing to machine control. It stays in beta until 1.0.0, while each function is tried on real machines. Start with the built-in emulator, then a dry run, then scrap material.

## What it does

| Area | In this version |
|---|---|
| **Drawing** | Lines, arcs, circles, ellipses, splines, polygons, slots, rounded or chamfered rectangles; dimensions, constraints, snapping, arrays; engraving and stencil fonts; finger-joint boxes, inlays |
| **Toolpaths** | Profiles, pockets, engraving, V-carving, chamfers, textures, facing; rest machining, arc, helix or ramp entry; holding tabs; every wizard follows the same steps, with a clickable preview |
| **Relief and 3D parts** | Relief from shapes, a picture or a 3D part; pockets, holes and chamfers recognised in a STEP, STL or SolidCraft model |
| **Drilling** | Plain, countersunk, chamfered, counterbored, stepped, deep, thread-milled, bored, spotted, keyhole |
| **Several parts** | Grid of copies, filled sheet, common cuts, parts from several projects on one sheet; tight nesting **being tested** |
| **Simulation and cost** | Material removal in 2D and 3D, block by block replay, section view, stopwatch, warnings; part cost |
| **Before sending** | Program checked against the machine, stock and clamps; dry run, checklist |
| **Machines** | Grbl 1.1 and grblHAL over USB, tool change with Z reset; Isel with IMC4 board, emulator; guided calibration, probe, camera; the 3018 table and spoilboard drawn as they are |
| **3D views** | Mouse gestures from CATIA, SolidWorks, Fusion, Tinkercad or Blender, or your own |
| **Tools** | Numbered magazine, top speed per cutter, wear, breakages, purchases, Fusion and Vectric libraries |
| **In class** | Student mode protected by a password, work hand-in, running queue |

**Opens**: `.mkc`, DXF, DWG, SVG, `.c2d` (Carbide Create), STEP, STL, `.sc` (SolidCraft), G-code, and pictures as a background or a relief.
**Writes**: `.mkc`, Grbl G-code, adjustable ISO, Isel NCP, `.iso` for GPilote, DXF, DWG, SVG, PDF, STL (relief).

## Still being tested on real machines

The Grbl sender reworked in 0.4.0 and the inch G-code have only run on the emulator. Take care with tool changes, probing, calibration, program resume and Isel control: they move the machine. On a new 3018 project the spoilboard is in place by default: untick it if your table is bare. Tried it? [Tell us in the Discussions](https://github.com/FeBeSoft/makercraft/discussions), in English or French.

## Install

1. Download the zip from the [release page](https://github.com/FeBeSoft/makercraft/releases/tag/v0.4.1-beta.20261225) and extract it wherever you like.
2. Run `makercraft.exe`. It is not signed yet (certificate being checked by Certum): if SmartScreen appears, choose "More info", then "Run anyway".
3. The program follows the language of Windows. To change it, use the opening screen, or the General page of the Options.
4. Open `exemple-porte-cles.mkc` and connect the emulator.

If Windows does not see a 3018 on USB, install the [CH340 driver](https://www.wch-ic.com/downloads/CH341SER_EXE.html). MakerCraft only connects to the Internet when you ask it to.

## Take part

Questions and ideas go to the [Discussions](https://github.com/FeBeSoft/makercraft/discussions), bugs to the [issues](https://github.com/FeBeSoft/makercraft/issues/new/choose). MakerCraft is also [looking for translators](https://github.com/FeBeSoft/makercraft/discussions/23): no coding needed, [the guide is here](https://makercraft.fe-be.fr/en/aide/traduire.html). Build notes and credits are in the [French page](README.md#développement--development).

Author: FIRRE Emmanuel (FeBe). Contact: [makercraft@fe-be.fr](mailto:makercraft@fe-be.fr). Licence: GPL-3.0-or-later, see [`LICENSE`](LICENSE).
