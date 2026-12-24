# Relief

A relief is carved into the thickness of the stock: a medallion, a small dish, a sunken photo, the top of a 3D part. You create it in the **Drawing** step, with the **Relief** button.

## Choosing the shape

**Shapes** starts from the closed outlines in the drawing. The dome rises from the edge to the middle of each shape, the rounded edge and the bevel work over the width you give, and the flat profile keeps straight edges.

**Image** (picture) reads brightness: light on top, or dark if you ask for it. A photo gives light, not volume, which is why faces often come out flat. A depth map, light in front and dark behind, gives a much better result. MakerCraft doesn't calculate one: you prepare it in another program and open it here like a picture.

**Colors** reduces the picture to a few shades and gives each one a height. It works well for a logo or a contour map.

**3D part** takes the STEP or STL from the project, seen from above. Only one side is machined: whatever is hidden under an overhang stays solid.

Smoothing removes pixels and steps. One millimetre is often enough.

## Placing it in the material

For a raised relief, the shape stands out from the background and the material around it is kept, cleared over a band, or removed everywhere. For a sunken one, the shape goes down into the sheet. Make the band at least as wide as the cutter, otherwise the foot of the relief can't be reached.

If the project already has a relief, the new one can replace it, keep the higher of the two, sit on top of it or cut into it.

## Machining

Two toolpaths are created. Roughing clears the material level by level with a flat cutter and leaves 0.3 mm. Finishing sweeps the surface in lines, preferably with a ball cutter. The gap between the lines sets the surface finish: the assistant shows the height of the ridges that remain. Halving the gap doubles the time.

A toolpath with no outline ticked machines the whole relief. Ticking a closed outline limits the work to that area, handy for going back over a detail with a finer cutter.

Always look at the result in the **Simulation** step: a detail narrower than the cutter doesn't appear there. Also check that the cutting part and the shank of the tool clear the depth you asked for.

The menu of the **Relief** button also exports the result as STL.
