# Text and finger-joint box

These two windows open from the **Draw** group in the Drawing step. They create ordinary drawing objects: you move, edit and machine them like the rest.

## Writing text

**Text** goes in steps: the text, the font, the position, then the machining. The preview stays on the right. There are three kinds of font.

A **single-line** font (**Single line**) is engraved in one pass, with a V-bit or a small ball cutter. It suits first names and marks. MakerCraft comes with twelve, accents included. Hershey Serif and Hershey Gothique double their lines to imitate a solid letter.

A **stencil** font (**Stencil**) is cut right through. Small bridges join the inside of A, O or 8 to the rest of the sheet, and nothing falls out. Four are supplied: Allerta Stencil, Saira Stencil One, Black Ops One and Stardos Stencil.

A **font installed on the computer**, such as Arial, gives closed outlines. You can clear them as pockets, V-carve them or cut them out. In a joined script, letters that touch form a single outline: a name cut out this way holds together in one piece, except for accents and dots.

Text is set straight, around a circle (top or bottom) or along a path. To follow a path, select it before opening the window. Text that is too long for its path is refused.

**Contour** (outline) says where the text goes: the outline of the selected object or, failing that, the current one. **New, named after the text** gives it one of its own, ready to be chosen in a toolpath. To correct it, undo with Ctrl+Z and open the window again: it has kept your settings.

In the **Machining** step, choose the toolpath to set up next: engraving for a single-line font; V-carving, pocket or cut-out for a solid letter. The toolpath assistant opens once the text is placed, with its outline already ticked. **Drawing only** stops there; it is what is suggested when a toolpath already machines that outline.

## A different text on each copy {#text-per-copy}

To engrave thirty key rings with thirty first names, draw just one. Open **Text**, choose **A different text on each copy** and keep `!!nom!!` where the name goes (*Name* means name). The **List** step takes the names, one per line, pasted or read from a text or CSV file.

The template accepts several fields, for example `!!nom!!` then `!!classe!!` on the next line. The list then has one column per field, separated by semicolons. A first line of headings (`nom;classe`) lets you give the columns in any order; without it, the order in the template applies.

The drawing shows the first name. Give this text its own engraving toolpath, then add the copies in the Nesting step: each one takes the next line. MakerCraft warns you if a name runs off the part, if the list is too short, or if lines are left over for another sheet. In that last case, select the text, open the window again and change **Start at line**.

Move the text as you like, the others follow. A text that has been stretched or edited point by point, however, no longer matches the list, and MakerCraft says so. The names are saved in the .mkc file: remember this before you share it.

## Building a finger-joint box

First measure the sheet with a caliper. Plywood sold as 5 mm is often 4.7 or 5.2, and the joint suffers for it. The thickness you enter gives the depth of the slots, and becomes the thickness of the stock.

The dimensions are outside or inside, as you prefer. The lid can be laid on top, joined like the bottom, or left out. The width of the fingers is adjusted to fit an odd number of them between two corners.

The **jeu** (clearance) widens each slot. With 0.1 mm, the parts fit together with slight pressure; try it on scrap before cutting the whole box.

At the end, MakerCraft offers the cut-out toolpath: outside outline, full thickness, corners relieved so that the fingers go all the way in, and tabs to hold the parts.
