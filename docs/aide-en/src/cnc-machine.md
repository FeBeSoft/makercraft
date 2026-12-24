# Machine

Choose the machine first: its travel, its spindle and its collets are used by every check that follows. **Choose the machine...** shows the ones in your workshop and the models in the library.

The material asked for here is the same as in the Stock step. The tool table fills in for it, with the recommended spindle speed, feed, plunge and depth per pass.

The vertical tabs to the left of the settings take you straight to a card. The lit tab is the card you are reading. They exist in every step that has at least two cards.

## The table and the travel

Enter the size of the table if it differs from the profile. A message tells you whether the stock fits in the travel. **Show the travel volume in 3D** draws the space the spindle can reach.

## The spoilboard

Tick **A spoilboard is laid on the table** and enter its size, thickness and material. **Allowed cut-in** sets how far a through cut may go into it: 0.2 to 0.5 mm is enough for a clean cut. Beyond that, the program is not written.

The table and spoilboard offered depend on the machine. The 3018 has its own, with its slots; a machine whose table MakerCraft doesn't know gets a plain bed.

If no spoilboard is declared, anything that goes below the stock is refused, since the cutter would touch the table.

## Fixed zones

A fixed zone is a place the cutter must never touch, whatever the stock: a stop, a screw, a probe. Its position is counted from the front left corner of the table and its height from the top of the spoilboard. **4 M6 spoilboard screws** places them at the distances set for the machine (on the 3018, 15 mm from the edges in X and 22.5 mm in Y, in the slots); adjust them to your setup afterwards.

## The dust shoe

If a dust shoe is fitted, enter its size and the length of cutter sticking out below the brush. MakerCraft warns you when the brush would press on the stock, or pass too low over a clamp.

**Keep for this machine** saves the spoilboard, zones and dust shoe. Your next projects on this machine will use them.
