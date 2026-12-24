# Bad result: what to change?

After a job, the Machines workshop offers a one-click review. If the result isn't “Success”, here is where to look. Change only one setting at a time, and try again on scrap.

| What you see | Probable cause | What to change first |
|---|---|---|
| **Burnt edges**, black marks, smell | The cutter rubs instead of cutting: chips too thin | Increase the feed, or lower the spindle speed. Check that the cutter is still sharp. |
| **Melted plastic**, chips stuck together | Same cause, and plastic tolerates it even less | Higher feed, lower speed, a single-flute cutter if possible, shallower passes. |
| **Frayed edges** (wood, plywood) | Fibres torn out at the top or the bottom | A sharp cutter, climb milling, a light finishing pass. A down-cut cutter for the top of plywood. |
| **Chipping, tearing** | Too much material removed at once, or a blunt tool | Shallower pass, slightly lower feed, new tool. |
| **Broken tool** | Too much force, often when plunging or in a corner | Shallower pass, slower plunge or a ramp, a shorter cutter sticking out less from the collet. |
| **Small part torn out** at the end of the cut | Nothing holds it when the last pass frees it | Add tabs, or make them thicker. Clamp the sheet closer to the part. |
| **Wrong by a whole diameter** | Wrong side of compensation | See [Cutter compensation](cnc-correction-rayon.md). |
| **Wrong by a few tenths** | Inaccurate tool diameter, bending, play in the machine | Measure the cutter, add a finishing pass, calibrate the steps per mm in the Machines workshop. |
| **Steps at the bottom of a pocket** | Z0 set on an uneven spot, or warped stock | Surface the stock or the spoilboard, set Z again. |
| **Shift during the job** | The machine lost steps | Lower the feed or the rapids, check the belts and the fastenings. The machine log keeps the alarms. |

## Before changing the settings

- Look at the simulation: it points out a rapid move through the material or a pass that is too deep.
- Check that the tool chosen in MakerCraft is the one in the spindle.
- Write down what you change in the review: the machine log keeps it, and you will quickly find the setting that worked.
