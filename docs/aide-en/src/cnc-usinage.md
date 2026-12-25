# Machining

The last step before the machine: read the checks, then write the program.

**Write the .nc...** opens a window in three stages. You choose what will be written, read the remarks, then tick the list of things to check at the machine.

## What will be written

An unticked toolpath stays in the project, it simply isn't machined this time. It's handy for redoing a single operation.

With several tools, there are two options. **One file per tool** lets you set Z zero again after each change. **A single file, with an M0 pause** works if MakerCraft sends the program: it lets you move the machine and set Z again during the pause. With another sender, Grbl refuses to move, so every cutter must stick out by the same length.

**Air cuts** speeds the cutter up where everything has already been removed. Keep the cutting feed if you have any doubt about the real size of the stock.

**Curves** writes real arcs (G2 / G3), or short segments if your sender has trouble with arcs. The **fineness of the segments** goes from 0.01 to 0.1 mm: the coarser it is, the shorter the file. This choice is kept for each machine, like the unit of the program.

The file name suggested has no accents, because some screens and SD cards read them badly. You can type another one.

For an Isel, a Charly Robot or an industrial controller, see [Other controllers](cnc-formats.md).

## Trying it safely

| How to run it | What it's for |
|---|---|
| On the part | Normal machining |
| In the air, above | Spindle off, the whole program runs higher up: you see whether it clears the clamps |
| In foam | A sheet of extruded polystyrene is fixed on the stock: you check the shape and the dimensions |

Do a run in the air for any new material, new cutter or feed you have never tried.

## The remarks

The checks compare the program with the machine, the stock on the table, the clamps, the spoilboard and the tool library. Each remark says what to change.

- **Could damage the machine**, with a stop sign: the program is not written. The cutter would leave the travel range, or touch the table or a clamp.
- **To fix**: a student can't continue without the teacher. Outside student mode, a tick box says you take responsibility. A part cut out without tabs is one of these, even a small one.
- **To read**: a speed far from the recommended value, an offcut that comes loose. A tick box confirms it has been read.

They don't see what isn't declared in the project. A clamp forgotten on screen is still a clamp on the table.

## Just before starting

The list reminds you of the essentials: stock that doesn't move when you push it, cutter length, zero set with this tool, safety glasses, hair tied back, a hand near the stop. It also names the hazard of the material and the class of dust extractor.

**To Machines** then loads the program into the Machines workshop. Nothing moves until you press **Start**.
