# Nesting (being tested)

Nesting arranges the parts of the drawing on the sheet with as little waste as possible. This feature is **being tested**: it hasn't been used on a real machine yet. Look at the layout, then at the simulation, before you cut.

Nesting doesn't duplicate the drawing. In the project it keeps the place of each copy on the sheet (position and angle), and every toolpath is replayed on each one. The drawing is still a single part, which you edit as usual: the copies follow.

It all happens in the **Nesting** tab of the ribbon, right after the Toolpaths step. You stay there after each operation.

## What counts as a part

The whole drawing makes a single part, with its holes, pockets, engravings and drilling points. For the layout, MakerCraft takes the envelope of the outlines cut by the toolpaths (outside or inside outline): hollows in a part are not filled with another one.

The “Construction” and “Dimensions” layers don't count.

## Setting up and calculating

**Nest** opens the calculation window. Enter the number of parts on the sheet, drawing included (the number of grid copies is suggested), then the rotations allowed. By default there are none: the parts stay as you drew them. Choose **half turn** to keep the wood grain running the same way.

The gap suggested is the room needed by the outside outline's cutter. You can increase it, for example to leave material around the tabs. Create the cut-out toolpath before nesting: the part is taken from the outlines cut by the toolpaths, and without one the window doesn't open.

**Compute** runs the search for the chosen time, and the preview shows the best layout found. **Stop** keeps that result. If not everything fits, the window gives the length of sheet you would need and **Place** stays greyed out.

## Fixed rows

With **Layout: in fixed rows**, you choose the number of rows, for example 2. Each part keeps its direction and takes a cell the size of the largest part, from left to right and then towards the back. The number of columns follows from the quantity. **Compute** gives the result at once. If the rows don't fit in the depth of the sheet, the window says so.

## After the layout

**Place** moves the drawing onto one of the arranged parts, and the others become copies. Tabs, start points and corner reliefs placed by hand follow the drawing and apply to every copy. Ctrl+Z puts everything back as it was.

**Center** moves all the parts together to the middle of the stock, without changing their layout. Shapes and dimensions stay the same; the original drawing moves with its copies, and Ctrl+Z puts it back.

## Adjusting a copy by hand

Each copy has a handle at its centre. Clicking the handle (or the copy in the list on the left) selects it, and an orange frame appears around it. Then:

- drag the handle to move it, or type its X and Y centre in the panel;
- type any angle, or pick 0°, 90°, 180° or 270° with one click. **Turn 90°** and **half turn** in the ribbon do the same. The copy turns around its centre, relative to the table;
- **Remove** takes it off the sheet. Ctrl+Z puts it back.

Grid copies become placed copies as soon as you turn, move or remove one. **Grid...** and **Fill the sheet** go back to a regular grid, **Single part** removes all the copies.

The panel points out a copy that goes over the edge of the stock, and two copies too close for the cutter to pass between them, with their numbers. It compares the outlines of the parts without their hollows: an L-shaped part may be flagged even though its neighbour fits in its corner.

In this step, each copy has its own colour, the same in 2D and in 3D. In the other steps, all the copies are purple, so that you don't mix them up with the drawing, in blue.

## Placing parts from other projects

**.mkc files** lays out on the sheet parts drawn in other projects. Start from a project without toolpaths: set its machine and its stock, then open this window, add the files and say how many of each you want. The calculation is the same as for copies.

Nothing is copied. The project keeps the path of the files and the place of each part; if you change a part in its own project, the sheet follows. A file that was moved is looked for beside the project of the sheet: to take everything with you, put it all in the same folder. If it still can't be found, MakerCraft refuses to write the program.

Each part keeps its toolpaths, tools, speeds, tabs and depths. The machine, the stock and the clamps are those of the sheet. A warning is shown if the thickness or the material is different. Toolpaths that use the same tool are grouped to limit tool changes.

Reliefs, surfacing, the second setup of a part and its own copies are not taken over.

## Setting the tabs of all the parts

The orange dots in the view show the tabs of the drawing and of each copy. The **Tabs** card in the left panel sets their number, width and height for all the parts at once, toolpath by toolpath. **Recommended size** goes back to the values suggested for the material, thickness and cutter.

To move a tab, choose the toolpath in the Toolpaths step and drag the tab on the drawing: the copies follow.

## A different name on each copy

The **Text** button in the Drawing step can write a different text on each copy. See [Text and finger-joint box](cnc-texte.md#text-per-copy). The **Nest** window then suggests as many parts as the list has lines, and the list of copies shows the name each one will carry. If you remove a copy, the names after it move up by one place.

## Limits

Parts are not placed inside the holes of others, and a part is never mirrored.

The calculation is done by [Sparrow](https://github.com/JeroenGar/sparrow) (Jeroen Gardeyn, MIT licence). MakerCraft then checks the gap and the edges itself, and refuses a layout that doesn't respect them.
