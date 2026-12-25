# Simulation

The Simulation step shows what the cutter will remove, before anything is sent to the machine. It reads the G-code MakerCraft has just written: what you see is what will be sent.

## What to look at

- **The machined part**, in 2D (seen from above) or in 3D.
- **The toolpaths**, hidden at first so that you can see the material. The *Toolpaths* button in the ribbon shows them in 3D: this is the path of the centre of the cutter, light at the surface and dark at the bottom. Around a corner, they therefore run beside the part.
- **The replay**: play, pause, block by block, and a slider to go to any moment. The current G-code line is shown opposite, with the position of the tool.
- **The code under the 2D view**: the current line stays visible while you watch the cutter move. A tick box hides it.
- **The toolpath tree**: the time of each one and its share of the total. Clicking one takes the replay there, the tick box skips it.
- **The cross-section**, along X, along Y, or both together: it shows the bottom of the pockets and what remains between two passes. In 3D, the material is removed on one side of each line; with both, a quarter of the part remains. On a thin sheet, the heights of the profile are exaggerated; the factor is written beside it.
- **The summary**: volume removed, time of each toolpath, and two alerts. A *rapid move in the material* means that a G0 move goes through the stock: don't run that program. A *air cut* cuts air: it's lost time, not a danger. The window that writes the program offers to speed it up.

Where the cutter went right through, you see through the sheet: at the end of a cut-out, only the tabs still hold the part.

## Moving around the part

To begin with, the 3D gestures are those of CATIA, copied into a personal profile you can change. Hold the wheel down to move the view. Hold the right button as well to rotate, or click it briefly and then drag to zoom. Turning the wheel zooms too. On a touchpad the left button is enough: it rotates, and moves the view while you hold Shift.

**Options > General**, **Mouse** tab, sets each gesture of that profile. It also offers ready-made ones: CATIA, SolidWorks, Fusion, Tinkercad or Blender; switching to one doesn't erase yours. The direction and speed of the wheel are set there too. These gestures work in every 3D view of the workshop.

At the top right of each 3D view, four small icons recall the gestures: rotate, move, zoom, starting view. Hover over one to read its gesture; it lights up while you make it. Clicking the house brings the starting view back.

## Timing the job

The stopwatch gives the machining time of the whole program, of one toolpath, or of a few blocks. Choose in the **Time** list. For blocks, type both numbers, or click the first one in the code under the 2D view, then the last one while holding Shift.

The replay follows this stopwatch. At x 1, the tool moves at the speed of the machine; x 10 is ten times faster. The time comes from the feeds in the program: the machine takes a little longer, because it speeds up and slows down, and tool changes are not counted.

## Before going to the machine

The ribbon in this step offers three documents:

- **Process sheet**: stock, clamping, zero, tools, toolpaths in order, time, points to watch. Print it and keep it beside the machine.
- **Paper template** at 1:1, over several A4 sheets if needed. A 50 mm line lets you check that the printer didn't shrink the page. The red cross marks the work zero.
- **Stock check**: a small `.nc` file that goes round the stock, spindle off, at a safe height, with a pause at each corner. It lets you check that the stock really is where MakerCraft thinks it is. It goes round the declared clamps, or over them if there isn't room. A clamp missing from the project won't be avoided.

## Limits

The simulation assumes a perfect cutter that doesn't bend, and a machine that never loses steps. It does not replace a first try on scrap.
