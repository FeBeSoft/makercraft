# Stock

The stock is the sheet or block placed on the machine before machining. Really measure it: a thickness that is 1 mm out means a cut that doesn't go through, or a damaged table.

## Size, material and zero

Enter the length, width and thickness, or use **Fit to drawing** in the ribbon, which takes the size of the drawing plus 10 mm all round. The material decides the speeds offered. For wood, enter the grain direction too: fine details break when they run across it.

The work zero can be set on nine points of the stock. In Z, it is on the top, or on the spoilboard if the top is uneven. In that second case, the thickness you enter must be the real one.

**Stock on the table** says where you placed it. That is how MakerCraft knows whether the part leaves the travel range, or whether a fixed zone is in the way.

The 3D view shows the table, the spoilboard, the stock and the clamps. The 3018 has its real T-slot table; other machines get a plain one. The **Show** group in the ribbon hides whatever blocks the view, without changing the project: table, spoilboard, stock, clamps and drawing are each hidden separately, in 2D and in 3D. In the other steps, everything stays visible.

## Holding the stock

**Add a clamp...** places several clamps, screws or G-clamps in one go. Measure what is fitted: the height protects the cutter, but also the collet nut, which is wider. The clearance is added all round.

For a screw, choose the head: **Countersunk**, **Counterbored** or **Exposed head**, then the size. **From the edge in X** and **From the edge in Y** place it at the same distance from all four corners, 7.5 mm to start with. The red area is where the cutter is not allowed to go: the clamp and its clearance.

The cutter only crosses a clamp above its height. If a toolpath goes through one, the program is not written.

**Double-sided tape under the stock** can be combined with clamps. Keep tabs on your cut-outs: the taped area shrinks as machining goes on. **Packing underneath** takes into account the thickness of the spacers between the spoilboard and the stock.

## Changing the clamps midway

In the Toolpaths step, **Stop the machine and wait** puts a pause before the chosen toolpath, with an instruction that will show on the control screen. You can add one clamp there and remove another. Fit the new one before taking off the old one, so that the part is always held.

## Several setups, or both sides

**Add a setup** is for machining the underside, or for holding the part another way. Each setup has its own stock, zero, clamps and program. When you flip the part, the drawing is still seen from the first side and MakerCraft turns the program over.

Accuracy depends on how you locate the part: use the same reference edge again, or drill two locating holes in the first setup.

## Checking that the stock is flat

**Check before machining** asks for the height measured at several points. Set Z zero on the first one with a sheet of paper, then go down to the same friction on the others. MakerCraft gives the difference, and says whether to shim, tighten or surface. A 0.3 mm engraving does not forgive a sheet that bows by 0.5 mm.

## A nest for a batch

**Cut a recess for the stock** writes a program that cuts the shape of the stock into the spoilboard. Each part of the batch then drops into the recess, without setting the X Y zero again. Check first that no spoilboard screw is underneath.
