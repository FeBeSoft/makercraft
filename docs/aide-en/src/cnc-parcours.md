# Toolpaths

A toolpath combines a tool, a depth and one or more outlines from the drawing. The paths appear at once in the 2D and 3D views.

## The part's tools

The **Tools** step keeps the list of tools that will be used. **Library** opens the tool library and the store; tick the ones you want at hand. The project keeps a copy of them: it can be read on another computer, even if the library isn't the same.

If a sheet later changes in the Tools workshop, the step shows the project's values beside those of the sheet. **Reload the sheet** updates the copy. Nothing changes without your agreement. In student mode, only the tools opened to students are offered.

The T number written in the G-code is the one in the store. A tool from outside the store gets the first free number.

## Creating a toolpath

A button in the ribbon (**Outside contour**, outside outline; **Pocket**, pocket; **Drilling**, drilling...) opens the assistant. It goes in the same order for every toolpath: the outlines, the type, the tool, the depths, the roughing cut then the finishing cut, and the tabs for a cut-out. A step the toolpath has no use for doesn't appear.

On the right, a preview shows the drawing: clicking a path chooses its outline, which turns orange. In the following steps, clicking the preview switches between the cross-section and the drawing. The type and the outlines can also be changed on an existing toolpath, by opening it again.

The speeds come from the library, for the project's material and machine; you can change them, and the recommended value stays on screen beside them.

The **Depths** step starts with the **Total depth** and the **Pass depth**. The cross-section below follows what you type: the stock, the spoilboard, the room taken by the cutter, the passes as dotted lines and the tabs.

The **starting depth** is 0 when you begin from the top of the stock. To engrave at the bottom of a 3 mm pocket, enter 3: the cutter doesn't go through empty space again. Be careful: if the pocket hasn't been cut first, the tool plunges into the material in one go.

Double-clicking a toolpath opens its settings again.

## Direction and finishing

These settings don't appear in student mode.

In **opposition** (conventional milling), the default, the cutter pushes against the material; a small machine copes better this way. In **avalant** (climb milling), the surface is often cleaner, but the cutter pulls the part towards itself: you need a machine without play.

A pocket is cleared in rings, or **In lines** at the angle you choose. The edge is then followed at the end of each pass, to remove the steps left by the lines.

For an accurate size, leave 0.2 to 0.3 mm on the walls and tick **Finish the walls**: the cutter goes round once more at full height, leaving no pass marks. The bottom has its own allowance and its own finishing pass. Roughing can be left to another toolpath, with a larger cutter: in that case, set it to “Already done by another toolpath”.

The depth per pass is a maximum. For 5 mm at 2 mm at most, MakerCraft makes three passes of 1.67 mm.

## A thin skin instead of tabs

For a thin sheet (plywood, OSB), enter 0.2 to 0.5 mm in **Leave at the bottom** for an outline that goes through, with no bottom finishing. The part stays held by that skin, which you cut with a knife. In that case, untick **Leave tabs**.

## Going into the material and out again

By default, the cutter plunges straight down. Cheap flat cutters cut badly at the centre; the **Entry and exit** group offers three other ways down.

| Lead-in | What the cutter does |
|---|---|
| Tangent arc | It plunges into the waste, then joins the outline in a quarter circle |
| Helix | It goes down while turning, in the waste or in the middle of the pocket |
| Ramp | It goes down while moving along the path |

The **arc exit** and the **Stepover** remove the mark left where the loop closes. The arcs stay in the waste: if they would touch the part or a neighbouring copy, they are made smaller or moved, and if there is no room at all the cutter goes down in a ramp. Between two copies that share a kerf, the remaining portion is done with a straight plunge.

To choose where the cutter goes in, select the toolpath then **Start points** in the ribbon: drag the point, or click the outline. A tab keeps its place, the start moves beside it.

## Clearing the corners for a joint

A round cutter leaves a rounded shape in inside corners, and a square tenon won't fit. **Inside corners**, in the settings of an outline or a pocket, adds a small back-and-forth move in each corner.

| Relief | Notch |
|---|---|
| At 45° | A little in both walls |
| Horizontal | In the left or right wall |
| Vertical | In the top or bottom wall |

The relief follows the diameter of the tool: there is nothing to redo in the drawing if you change cutter. To set the corners one by one, choose **Reliefs** in the ribbon, then click a corner until you get the relief you want. The Reliefs command in the Drawing step still exists; don't use both on the same corner.

## Finishing a pocket with a small cutter

First clear the pocket with a large cutter. Then create a second pocket on the same outlines, with a smaller cutter, and choose **What a large cutter left** under **Rest machining**. The toolpath then only goes into the corners and narrow places.

## V-carving

**V-carving** suits letters and closed motifs. The cutter follows the middle of the shapes, and the wider the line, the deeper it goes; its sides touch both edges and the corners stay sharp. The angle of the cutter must be filled in on its sheet.

An open line, such as single-line text, has no width: the cutter follows it at the depth you set. You can choose both in the same toolpath.

The depth you set is never exceeded. A shape that is too wide keeps a flat bottom, cleared with the tip or left raised. For a clean bottom, first cut a pocket with a flat cutter: the assistant gives the allowance to leave on the walls.

## Chamfering an edge

**Chamfer** breaks the edge of a part or a hole with a V-bit. Enter the width seen from above; the depth follows from it. Do it before the cut-out, while the part is still attached to the stock.

## Texturing a background

**Texture** fills a shape with small gouge strokes, slightly irregular in length and depth. **Another one** draws new strokes.

## Drilling

The **Drilling** assistant goes in steps, with the cross-section of the hole on the right, full height: it follows each setting, countersink included. Clicking the preview switches to the raised view, the same sheet sawn through the middle of the hole, and clicking again goes back to the cross-section.

1. **Toolpath**: choose the outline that carries the circles, from the list or by clicking the preview of the drawing. If there are circles of several diameters, say which one to drill.
2. **Type of hole**: click its picture.
3. **Tool**: the tool suggested can be replaced with another from the list.
4. **Drilling**: the hole diameter, which changes the size that is drilled without touching the drawing (**As drawn** puts it back), a reminder of the stock thickness, the total depth (**Whole stock**, all the stock, or 0.2 mm more to break through), the start, then how to make the hole, depending on the tool.
5. **Countersink, tool 2**: only for a drilled countersunk hole. Enter the diameter at the surface and choose the conical cutter: 6.5 mm with a 90° cutter makes a cone 3.25 mm deep. The calculation assumes a sharp tip. If yours has a flat, the hole will be wider; try it on scrap.
6. **Cutting: roughing**: the speeds of the tool, and those of the conical cutter if there is one.
7. **Cutting: finishing**: only when a cutter turns inside the hole. A drill has no finishing pass, so the step disappears.

A drilled countersunk hole gives **two linked toolpaths**, the countersink then the drilling. Double-clicking either one opens the assistant for both at once; going back to a plain hole removes the countersink.

A **Stepped hole** has several diameters on the same axis. A single flat cutter can do it all by turning; otherwise each step takes a cutter of its own diameter, in a separate toolpath.

When you create it, the **Drilling** step offers to **spot the holes first**, so that the drill doesn't wander as it goes in, and to **deburr the entry afterwards**, with a small chamfer. These are toolpaths like any others, placed around the drilling.

When the hole is deep, from three times the diameter of the drill, MakerCraft sets the pecking and shortens the plunges. It warns you beyond seven times, or if the cutting part is shorter than the hole.

At the last step, **Keep these settings** turns them into a profile, “M3 countersunk hole” for example. The assistant will suggest it for the same type of hole at the same diameter. In another sheet, a through hole stays a through hole.

Between two plunges, the drill comes out of the hole to clear the chips (full-retract pecking), or backs off slightly on the spot (**brise-copeaux**, chip breaking). The plunges can get shorter as the hole goes down. **Tip breaks through** adds the height of the cone, so that a through hole has its full diameter right to the bottom.

With a **flat cutter smaller than the hole**, there is no plunging any more: the cutter turns inside each circle (interpolation). Roughing by levels leaves a little material on the radius (**Allowance left**, allowance left, 0.1 mm by default), then a finishing helix goes down along the wall to the bottom. A **countersunk** hole is then done in the same toolpath, with the same cutter: enter the diameter at the surface and the angle of the screw head (usually 90°). In the cone, the finishing helix goes down in small steps ( 0.1 mm per turn): a flat cutter leaves fine steps of that height. A single Ø 2 mm flat cutter is therefore enough for a tag: holes, countersinks, engraving and cut-out.

To keep the drill from wandering, do a **Spotting** first: 0.5 mm deep, with an engraving bit, on the same outline.

## Flattening a board

The **Surfacing** toolpath follows no layer: it sweeps the whole stock and goes 13 mm past it all round. Nothing may stick up above the top; hold the board by its sides, with wedges. The other toolpaths count their depth from the old top: set Z zero again afterwards.

## Heights

Each toolpath can have its own travel height between two areas and its own height for the start of the plunge, lower than the project's to waste less time. It always starts and ends at the project's safe height.

## The machining order

The left panel shows the toolpaths in the order they will be done, grouped by tool. Drag a toolpath or a group to move it. The box on the left skips it without deleting it.

**Best order** suggests a sequence: drilling, pockets and engraving, then the inside cuts, and the outside outline last, since the part comes loose. When the rules are equal, it looks for the fewest tool changes. Each line says why. You apply it, or keep your own order.

A tool that appears at two places in the list is fitted twice.

Ctrl+Z undoes the last toolpath change, deletion included.

## Tabs

On the last pass of a cut-out, nothing holds the part any more: it vibrates, lifts or jams against the cutter. A tab is a small piece of material left at the bottom of the kerf. The part stays in place to the end, and you then free it with a fine saw or a chisel.

Tick **Leave tabs** in the toolpath's settings, or use **Tabs** in the ribbon. This choice only exists for cut-outs: outside outline, inside outline, on the line. An outside outline has them by default, at the size recommended for your sheet and your cutter; as soon as you change a value, MakerCraft keeps yours.

The width is that of the material that really remains: the cutter lifts earlier to allow for its radius. The height is measured from the underside of the stock. For a 3 mm sheet and a 2 mm cutter, the recommendation is 3 mm wide and 0.5 mm high.

MakerCraft places four tabs per outline, in the middle of the sides. Beyond four, the extra tabs go on the long sides first. The assistant recommends a number and a size from the material, thickness, cutter, depth per pass and size of the part, and says why. Tell it if double-sided tape also holds the part: half as many are then needed. You can always set the number by hand. You can also give a spacing. To choose them yourself, work in the 2D view:

- clicking the outline adds a tab;
- dragging a tab moves it;
- clicking a tab then pressing Delete removes it.

**Place automatically** goes back to automatic placement.

## Several copies on the sheet

In the **Nesting** tab of the ribbon, the **Grid...** button repeats the drawing and all its toolpaths in columns and rows. The drawing stays the bottom left part: place it in that corner of the stock before filling. **Fill the sheet** works out how many copies fit. In the plan of the cells, below the settings, one click removes a copy (a failed part to redo, a flaw in the stock); a second click puts it back. The drawing's cell, at the bottom left, always stays.

The gap between two parts is the diameter of the outside outline's cutter. Two neighbouring parts then share the same cut, and the cutter only goes through it once. Untick **From the tool** to make it larger; each part then has its own outline. If copies go off the stock, a warning is shown.

By default, each toolpath is done on all the parts before moving to the next. With **Finish each part before the next**, a part is completed before its neighbour is started, so you can stop midway without losing the first ones. Either way, the copies add no tool changes.

When two parts are close together, the cutter working on one passes right by the tabs of the other. MakerCraft lifts it at that point: the neighbour's tabs are spared.

## When the size is off

A cutter marked 3 mm often measures 2.95. **Correct the size...** asks what you wanted and what you measure with a caliper, then works out the real diameter. It is kept with the cutter and used by every toolpath after that. It is forgotten when you change the cutter.

For a part that must be accurate, do the roughing first, measure, correct, then run the finishing pass.

## Keeping a toolpath for later

**Save as template** keeps the settings without the outlines. **From a template** loads them into another project; you only have to choose the outlines.

## Before you start

Outlines the cutter can't get into are drawn in red: they will stay solid. The **Machining** step lists the other problems, and doesn't write the program if a path goes through a clamp or leaves the travel range.

For a first try, use scrap, make few copies, and keep a hand near the emergency stop.
