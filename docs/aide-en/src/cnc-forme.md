# Form tool

A moulding cutter, a round-over bit or a special chamfer cutter fits none of the categories in the tool library. Draw its profile, and MakerCraft uses it to calculate the toolpaths and for the simulation.

## Drawing the profile

Measure the cutting part with a caliper and draw it at 1:1, beside the part, on an outline of its own. The cutter stands upright, tip down. One half is enough: the line starts from the axis, follows the cutting edge and ends at the widest point. The full silhouette works too, with the axis in the **Middle**.

In the **Tools** step, open **Form tool**, choose the outline and the axis, check the silhouette and the dimensions shown, then give it a name. The cutter is stored in the library and selected for the part. The line can then be deleted from the drawing.

## What the toolpath gives

An outside or inside outline is set by the tip of the cutter: the part is to size at the bottom of the cut, and the moulding bites above it, into the part. With a pointed profile, the tip follows the line exactly. On the line, the cutter's axis follows the path, as with other tools.

The depth sets how much of the profile is working. The cross-section in the assistant and the simulation show the result before you cut.

No table gives the speeds for a form tool. Start from the manufacturer's values, at the widest diameter, and go down in several passes. A large moulding cutter needs a rigid machine: on a small 3018, stay below 6 mm at the widest.

A part hidden under a wider one, as in a dovetail, can't be calculated. The window points it out and treats it as solid.
