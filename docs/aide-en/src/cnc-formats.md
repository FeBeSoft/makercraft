# Other controllers

You set the program format in the window that writes it, on the **Format** line. The choice is remembered for the machine. Only the Grbl format has already cut parts: for the others, begin with a run in the air, spindle off, one hand on the stop.

| Format | For which machine |
|---|---|
| Grbl (.nc) | 3018 and most small routers with an Arduino-type board |
| Adjustable ISO | An industrial controller: line numbers, T M6 tool changer, G4 unit, M2 or M30, according to its manual |
| NCP Isel | Isel's own programs, Remote and ProNC |
| GPilote (.iso, or .pcb with the Charly Interface) | Charly Robot machines, with the **For GPilote...** button |

## Programs in inches

The **Program unit** line chooses between millimetres (G21) and inches (G20), for Grbl and the adjustable ISO format. The choice is remembered for the machine and doesn't depend on the display: you can work in inches on screen and keep a program in millimetres. NCP, GPilote and the IMC4 board stay in millimetres. Run a first program in inches in the air, spindle off.

The display is set in **Options > General**, on the **Display units** line. In inches, a field also accepts `1/8`, `1 1/2`, or a value with its unit such as `3mm`.

## Isel router with an IMC4 board

This board doesn't read G-code. The Machines workshop controls it through a separate window, **Fraiseuse Isel** (Isel router): MakerCraft translates the `.nc` and sends it move by move.

Begin with the emulator, offered in the list of ports, to see how it goes without a machine. Then, in order:

1. **Initialiser** (initialise), after closing any other program that talks to the machine.
2. **Machine zero**: the three axes look for their switches. Clear the table and raise the tool before you click.
3. Bring the tool to the origin of the part, then **Work zero here**.
4. **Open .nc...**, read the remarks, tick the check and start.

The **Esc** key stops the movement and the spindle. After a stop, the position is read back from the board. A slanted descent is done in two stages, flat first and then down: the board doesn't guarantee both together.

If a dimension comes out wrong, check the pulses per millimetre in **Set up the machine** with a 50 mm move measured with a ruler.

## Charly Robot, with GPilote

**For GPilote...** writes an `.iso` file, or a `.pcb` if the Charly Interface is installed. In GPilote, load it first in **Test sans robot** (test without the robot, a mode of GPilote) mode and watch the simulation. The stock thickness is typed in by hand there, unless you chose Z0 on the spoilboard: it is then already included, and you must enter 0.

The `.pcb` format was written from two sample files. Prefer the `.iso` if GPilote accepts it.

## Reusing old Charly files

MakerCraft doesn't read these files itself: it hands them to the Charly Interface, a separate free program installed from **Options > Machines** (version 0.2 or later). Without it, the menu line stays greyed out.

**Import > Charly Robot** then opens three kinds of file:

- `.cao`: the drawing, with its layers, and its texts turned into outlines;
- `.fao`: the path of the tool, as a drawing you can reuse. The old files from 1999 can be read too;
- `.pcb`: the GPilote program, shown in the same way.

The imported path follows the centre of the cutter. To make the part again, start from the `.cao` when you have it: you will choose your own tool and passes.
