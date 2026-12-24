# Simulation

The Simulation step shows what the cutter will remove, before anything is sent to the machine. It reads the G-code MakerCraft has just written: what you see is what will be sent.

## What to look at

- **The machined part**, in 2D (seen from above) or in 3D.
- **The toolpaths**, hidden at first so that you can see the material. The *Toolpaths* button in the ribbon shows them in 3D: this is the path of the centre of the cutter, light at the surface and dark at the bottom. Around a corner, they therefore run beside the part.
- **The replay**: play, pause, block by block, and a slider to go to any moment. The current G-code line is shown opposite, with the position of the tool.
- **The code under the 2D view**: the current line stays visible while you watch the cutter move. A tick box hides it.
- **The toolpath tree**: the time of each one and its share of the total. Clicking one takes the replay there, the tick box skips it.
- **The cross-section**, in X or Y: it shows the bottom of the pockets and what remains between two passes. In 3D, the material is removed on one side of the line. On a thin sheet, the heights of the profile are exaggerated; the factor is written beside it.
- **The summary**: volume removed, time of each toolpath, and two alerts. A *rapid move in the material* means that a G0 move goes through the stock: don't run that program. A *air cut* cuts air: it's lost time, not a danger. The window that writes the program offers to speed it up.

## Before going to the machine

The ribbon in this step offers three documents:

- **Process sheet**: stock, clamping, zero, tools, toolpaths in order, time, points to watch. Print it and keep it beside the machine.
- **Paper template** at 1:1, over several A4 sheets if needed. A 50 mm line lets you check that the printer didn't shrink the page. The red cross marks the work zero.
- **Stock check**: a small `.nc` file that goes round the stock, spindle off, at a safe height, with a pause at each corner. It lets you check that the stock really is where MakerCraft thinks it is. It goes round the declared clamps, or over them if there isn't room. A clamp missing from the project won't be avoided.

## Limits

The simulation assumes a perfect cutter that doesn't bend, and a machine that never loses steps. It does not replace a first try on scrap.
