# Drawing

Here you draw the outlines the cutter will follow. An outline is a layer: put the drilling on one, the cut-out on another, and each toolpath will take its own. In the list of outlines, drag a name or its colour dot to change the order; it is kept with the project.

Start a command from the ribbon, then click the points in the view or type their values. The line below the view always says what the command is waiting for. While it is running, the help area shows the command's page.

## Entering points and values

| What you type | What it gives |
|---|---|
| `40,25` | The point X 40, Y 25 |
| `@30,0` | 30 mm to the right of the previous point |
| `50` | 50 mm in the direction of the mouse |
| `W/2` | Half the width of the stock; `H` is its height |

Enter confirms or finishes, Esc cancels. A right click shows the command's options. F8 locks lines to horizontal and vertical.

## Importing and exporting

When you import a DXF, DWG, SVG or STL, a window shows the file on the stock before adding it. Check the dimensions shown first: a drawing twenty-five times too small or too large comes from mixing up inches and millimetres, and is corrected with the unit or the scale. You also choose the outlines to take, the place on the stock, and the width of the small gaps to close. Your last choices are kept for each format.

An **STL** is a solid part. Choose which way it lies, then the height at which to take the outline: MakerCraft draws the section of the part at that height, ready to be machined.

Exporting goes through the same window, with the outlines to keep. For a PDF, you set the page and the scale; at 1:1, the printed sheet serves as a template.

The **Check** card points out open outlines, ends that cross, duplicate lines and those shared by two objects. *Show* puts the defect in the centre of the view, *Repair* corrects whatever doesn't need a decision from you; Ctrl+Z undoes it.

## Selecting and transforming

A click selects one object, a dragged rectangle selects several. The orange frame moves, scales and rotates. With Shift, it works from the centre, or in 15° steps. Enter opens the dimensions of the selection. They are measured from the middle; the small nine-point square changes that reference. A circle has its centre, radius and diameter: changing one changes the other.

The corners of a rectangle can also be set in **Properties**: square, rounded or chamfered. A chamfer is given in X and Y, or in X and angle; **Symmetrical** keeps X and Y equal. For another closed shape, the radius can be changed if all its rounded corners are the same.

Double-clicking a tool in the ribbon keeps it active: it starts again until you press Esc. Commands that open a window (text, star, clamp, toolpath...) open it again after each confirmation, until you choose **Cancel**.

## Importing and checking

**Import** reads DXF, DWG, SVG and Carbide Create's `.c2d`. A STEP part is shown in 3D. **Check the paths** then looks for anything that would make a toolpath fail: an almost closed outline, a duplicate line, a crossing.

A **background picture** can be traced over or vectorised. Enter its real width; it is never machined.

# The commands

## Line {#line}

Click the start, then each following point. **Clore** (close) joins back to the first point, which a pocket or a cut-out needs. Enter finishes and leaves the line open.

Separate lines that touch will work, but a polyline is easier to edit.

## Polyline {#pline}

A series of segments and arcs that forms a single object. The **Arc** option switches to arcs, **Clore** (close) closes the outline. Prefer it to lines for a shape to cut out.

## Rectangle {#rectang}

Click one corner, then the opposite one, or type `@80,40` for 80 mm by 40. The button's menu offers chamfered and rounded corners; the distance or radius is set in the bar below the view, before or while you draw, and then two clicks are enough.

An inside corner can't be sharper than the radius of the cutter.

## Circle {#circle}

The centre, then the radius or the diameter. For drilling, put the circles on an outline of their own, at the diameter of the finished hole. The menu also offers two points, three points, and circles tangent to existing lines.

## Arc {#arc}

By three points, the simplest: start, a point along the way, end. The other methods in the menu start from the centre, the angle or the chord. The order reads from left to right in the name: “Start, center, end” is start, centre, end.

## Ellipse {#ellipse}

The centre, the end of the first axis, then half the length of the second. **Elliptical arc** also asks for the start and end angles.

## Polygon {#polygon}

The number of sides, the centre, then the radius. **Inscrit** (inscribed): the corners are on the circle. **Circonscrit** (circumscribed): the sides touch it, and the radius is then half the distance across the flats, as for a nut.

## Point {#point}

A point is a marker, for drilling or for snapping to, for example. **Multiple points** carries on until Enter.

## Spline {#spline}

A smooth curve through the points you click. Enter finishes, **Clore** (close) closes it. A few well placed points give a cleaner curve than many close together.

## Move {#move}

Choose the objects, Enter, then a base point and where it goes. The base point can be anywhere: a corner of the part makes placement exact. `@10,0` moves 10 mm to the right.

## Copy {#copy}

Like Move, but the original stays. The command carries on: each click places another copy, Enter finishes. For regular copies, use Array instead.

## Rotate {#rotate}

The objects, the centre of rotation, then the angle. A positive angle turns anticlockwise. **Reference** aligns with an existing direction without knowing the angle.

## Mirror {#mirror}

The objects, then two points that form the axis. The command then asks whether to delete the original. To flip in place without choosing an axis, use **Retourner** (flip) in the button's menu.

## Offset {#offset}

The distance, the object, then the side. A parallel copy appears at that distance.

There is no need to offset by the cutter's radius: outside and inside toolpaths already do it.

## Fillet {#fillet}

Rounds a corner. Set **Radius** first, then click both sides. With a radius of zero, two lines that don't touch are extended to where they cross. **Polyline** rounds all the corners at once.

In an inside corner, choose a radius slightly larger than the cutter's: it turns without stopping.

## Chamfer {#chamfer}

Cuts a corner at an angle, in the plane of the drawing. Set **Distance**, then click both sides. To break the top edge of the part, you need a Chamfer toolpath instead.

## Scale {#scale}

The objects, the point that doesn't move, then the factor: 2 doubles, 0.5 halves. **Reference** works out the factor from an existing length and the one you want.

## Trim {#trim}

Removes the part of a line that goes past another. Click on the side to remove. With Shift, the command extends instead of cutting.

## Extend {#extend}

Lengthens a line up to the next one it meets. Click near the end to extend. With Shift, the command trims.

## Break {#break}

Opens a line between two points. The click that chooses the object counts as the first point; the **First point** option lets you give a more precise one.

## Join {#join}

Joins lines end to end into a single object. The ends must touch. If a small gap remains, **Repair** closes it, up to 0.05 mm.

## Explode {#explode}

Splits a polyline, an array or a block into simple objects. An exploded array can no longer be adjusted in Properties.

## Array {#array}

Repeats the selection in rows and columns, or around a centre. Choose the objects before starting the command: the array is created at once, and its number and spacing are set in **Properties**.

To repeat a part with all its toolpaths, use the grid in the Nesting step.

## Align {#align}

Places one object against another. Give a point on the object, then where it goes. A second pair of points also rotates it. Scaling is offered at the end.

## Stretch {#stretch}

Moves one end of the shape and lengthens the rest. Draw a window **from right to left** around the corners to move, Enter, then the movement. This is how you change the length of a part without touching its ends.

## Edit a polyline {#pedit}

Closes or opens a polyline, joins neighbouring lines to it, smooths it, or edits its corners one by one. Right-clicking a handle does the same for one corner.

## Divide {#divide}

Places points at equal intervals along a line, from a number of parts. Useful for evenly spaced holes. The line itself isn't cut.

## Measure out {#measure}

Places a point every N millimetres, starting from the end nearest to the click. The last interval may be shorter.

## Lengthen {#lengthen}

Changes the length of a line or an arc, by adding a value, as a percentage or by giving the total length. Click near the end to change.

## Reverse direction {#reverse}

Changes the direction in which a line runs. On an open line, this is what swaps the left and the right of the tool.

## Smooth join {#blend}

Links two lines with a curve that has no corner. Click near the ends to link.

## Duplicates {#overkill}

Removes overlapping lines. A duplicate outline is machined twice; run this after importing from another program.

## Erase {#erase}

Choose the objects, then Enter. The Delete key does the same for a selection.

## Construction {#xline}

Endless lines used as guides. They go on the Construction outline, which is never machined. **Horizontal** and **Vertical** save giving a second point. A ray starts from a point and goes one way only.

## Dimension {#dim}

Shows a dimension on the Cotes outline, which is never machined. Click the two points, or the object for a radius, diameter or angle, then where the text goes.

## Constraints {#constraint}

A constraint keeps a property true when the drawing changes: two lines stay parallel, a hole stays centred. **Automatiques** (automatic) works out those that are already met. A **Driving dimension** changes the shape when you change its value.

## Measure {#dist}

Gives the distance, area or perimeter. Nothing is added to the drawing, the result is shown below the view.
