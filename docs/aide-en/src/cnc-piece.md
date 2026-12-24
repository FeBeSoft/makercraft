# Machining a 3D part

A part drawn in SolidCraft or another CAD program already contains all its dimensions. MakerCraft reads them and suggests the toolpaths, so you don't have to redraw everything flat.

## Opening the part

**Open** creates a project the size of the part, from a STEP file or a SolidCraft model (.sc). **Import** places it in the current project, STL included. A .sc file is read through the 3D preview SolidCraft stores in it when saving. If the preview is missing, save the model again or export it as STEP.

## Going through the operations

The **3D part** button in the Toolpaths step, or the **Import** menu in the Drawing step, opens the window.

First choose the top face. The part turns over or lies down, and the list is rebuilt. The stock takes the size of the part with a margin, or stays as it is in the project.

The list then gives each operation with its depth, its type of toolpath and a tool from the library:

- the outline of the part, with tabs;
- the pockets, including those that open onto an edge;
- the holes, drilled if there is a drill of the right diameter, otherwise milled. A counterbored hole gives two lines;
- the cut-outs, regular chamfers and countersinks, if the library has a cutter with the right angle.

Untick what you would rather do another way and change the tool if needed. **Create** adds one outline per operation and the toolpaths in the recommended order.

## What is left to check

MakerCraft points out what this method can't do: sloping or rounded surfaces, to be finished with a [relief](cnc-relief.md), and shapes facing downwards, to be machined with the part flipped. A chamfer on a single edge isn't picked up either.

Inside corners keep the radius of the cutter. A coarse STL gives faceted holes: prefer STEP.

Check the depths in the toolpath tree, then the result in the **Simulation** step.
