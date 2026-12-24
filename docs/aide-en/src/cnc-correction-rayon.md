# Cutter compensation: which side of the line?

The machine only knows one point of the cutter: its centre, called the **controlled point**. The G-code gives the path of that centre. What cuts the material is the edge of the cutter, one radius away: that is the **cutting point**.

If the centre follows the line of your drawing exactly, the cutter eats half a diameter on each side. With a 6 mm cutter, a 50 mm part comes out at 44 mm, and a 20 mm hole comes out at 26 mm.

<svg viewBox="0 0 520 220" width="520" style="max-width:100%;height:auto" xmlns="http://www.w3.org/2000/svg" font-family="sans-serif" font-size="13">
  <rect x="20" y="20" width="480" height="180" fill="#f4efe6" stroke="#999"/>
  <rect x="140" y="60" width="240" height="100" fill="#d9c7a6" stroke="#333" stroke-width="2"/>
  <text x="222" y="115">wanted part</text>
  <rect x="122" y="42" width="276" height="136" fill="none" stroke="#1f6fb5" stroke-width="2" stroke-dasharray="6 4"/>
  <circle cx="122" cy="110" r="18" fill="#1f6fb5" fill-opacity="0.25" stroke="#1f6fb5"/>
  <circle cx="122" cy="110" r="3" fill="#1f6fb5"/>
  <text x="30" y="215" fill="#1f6fb5">dashes: path of the centre (controlled point), one radius outside the part</text>
</svg>

## What MakerCraft does

The type of toolpath decides where the centre of the cutter goes:

- **Outside contour**: the cutter goes round the part, its centre offset outwards by one radius. The part keeps its dimensions. This is the right choice for cutting a part out of a sheet.
- **Inside contour**: the centre is offset inwards by one radius. The hole keeps its dimensions. This is the right choice for a through opening.
- **On the line**: no offset. Useful for engraving a line or splitting a sheet, never for a part that must be to size.

MakerCraft calculates the offset itself from the diameter of the chosen tool. The `.nc` file therefore already contains the corrected path: it doesn't use the G41 / G42 codes of industrial controllers, which Grbl doesn't know.

## Left or right, on an open line

On an open line there is no inside or outside. You speak of **left** or **right**, looking in the direction the cutter moves. If the direction of the line is reversed, left becomes right. For now, MakerCraft machines an open line “On the line”; choosing a side will come later.

## Why is my part too small or too large?

- **Too small by a whole diameter**: the toolpath is a “Inside contour” or “On the line” when it should have been a “Outside contour”.
- **Hole too large**: same cause, the other way round.
- **A few tenths out**: the cutter's diameter in the tool library doesn't match its real diameter (measure it with a caliper), or the cutter bends. A finishing pass with a small allowance corrects the latter.
