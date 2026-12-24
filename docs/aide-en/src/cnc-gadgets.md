# Inlay and guitar fretboard

These two windows are found under **Plus** (more), in the **Draw** group of the Drawing step.

## Inlaying a motif in wood

A V-inlay sets a motif in one wood into a sheet of another. The recess is carved into the sheet. The plug carries the mirrored motif, cleared all round, and is turned over into the recess. Both are made with the same cutter, so their sides have the same slope and the joint disappears when clamped.

Select the motif (closed shapes), then **Inlay**. All outlines with the same name are taken. Four dimensions set the fit:

- the **Recess depth**, the depth of the recess;
- the **glue gap**, the gap left at the bottom so that the sides meet before the face of the plug;
- the **height left to saw**, the height left to saw between the sheet and the backing of the plug once in place: the thickness of your blade and a little extra;
- the **margin**, the band cleared around the motif.

MakerCraft places the plug to the right of the drawing and creates two V-carving toolpaths. The one for the plug removes the material in passes, from the surface. If the plug is made in another board, enable only one of the two toolpaths at a time and set the work zero again between them.

Use a cutter of 60° or less. Glue the sides, clamp the upturned plug into the recess, let it dry, saw off the backing, then bring it flush with a scraper or a sander. Do a test on scraps of both woods: this feature has been checked by calculation, not yet on a real part.

## Inlaying with a flat cutter

In the menu of the **Inlay** button, the flat cutter version gives two flat parts, with nothing to turn over: a recess in the sheet, and the part cut out of the other wood. A round cutter can't make a sharp inside corner, so MakerCraft rounds the same corners on both, to the radius of the cutter. Use a thin one if the motif has points.

The **jeu** (clearance) separates the two edges. Start from 0.1 mm, test on scraps and adjust. It is taken off the part or added to the recess.

The recess is a pocket, or goes right through the sheet. When it goes through, a **shoulder** can widen the foot of the part: it slides in from below and stops by itself, flush with the top.

The part is placed to the right of the drawing. Both toolpaths use the same stock thickness: if the other wood is thinner, correct the depth of the part before you start.

## Drawing a guitar fretboard

**Fretboard** asks for the scale length, the length of string between the nut and the bridge. A Stratocaster-type guitar measures 648 mm, a classical one 650 mm. The position of each fret follows from it, and the twelfth falls in the middle.

Then enter the widths at the nut and at the twelfth fret, the number of frets and the wood to keep after the last one. With a **retrait** (setback), the slots stop short of the edge and can't be seen from the side. **Zero fret** adds a slot where the nut would be.

Three outlines are created: the outer shape, to be cut out last, the frets, to be engraved with a cutter as wide as their tang (often 0.6 mm), and the markers, to be cleared as pockets. A cutter that thin breaks easily: go down in passes of 0.2 to 0.3 mm.
