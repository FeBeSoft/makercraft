# Calibration

Each procedure opens in its own window, measures the machine and keeps the result with its date. With no machine at hand, the emulator lets you try them all: it has a slightly sloping table and a 50 mm square block with a hole in it.

## The table zero

It is set at the front left corner of the spoilboard and tells MakerCraft where the spindle is relative to the table. There are two stages: X and Y first, with the cross laser or the tip of the tool, then Z with the shim.

It is only valid for the session. An alarm, a hard stop or a loose cable clears it.

The spindle can then go and look at the other three corners, 5 mm above the spoilboard. A corner that is off means a crooked spoilboard or a squareness defect. Start with the nearest corner.

## The input test

Operate each switch by hand and watch its indicator. An indicator that stays off means a cut wire or a badly connected switch. One that is always on means an inverted switch, to be corrected with `$5` for the limit switches and `$6` for the probe.

## The laser and the tool

The cross laser is fixed beside the spindle. The machine drills a small cross, you bring the laser onto it, and MakerCraft remembers the offset. Never look at the beam or its reflection.

## Steps per millimetre

Ask for 100 mm, measure how far the axis really moved, and MakerCraft calculates the right setting. It writes it to the board when you finish. The table zero then has to be set again.

## Squareness

The machine drills the four corners of a rectangle and its centre. You measure the sides and the two diagonals. If they differ, X and Y are not square.

A small defect is corrected in each program as it is sent, without touching the file. Beyond 2 mm in 100, the gantry has to be adjusted.

## Flatness of the spoilboard

Five heights, at the corners and the centre, with the probe or the shim. MakerCraft separates what is a slope, which it follows when sending, from what is a dip or a bump, which has to be surfaced.

The “Corrections applied automatically” switch, in the machine sheet, turns both corrections off. A program in relative coordinates is sent without them, and the console says so.

## The probe

Before the first probing of a session, touch the tool with the probe, clip connected. Until MakerCraft has seen that contact, it refuses to go down.

“Set Z again” is used after a tool change: X and Y don't move. “Zero by probe”, in the **Home** tab, finds the top of the part, an edge, the front left corner or the centre of a hole.

If the tool touches nothing, the board goes into alarm and the procedure stops. The position isn't lost: unlock, raise the tool and start again.

## The spindle

A dial indicator fixed to the spindle, which you turn by hand, tells you whether it is straight. MakerCraft records the measurement; the adjustment is done with shims.

## Backlash

When an axis changes direction, it doesn't move off straight away: that is the play in the screw. With a dial indicator on the table, move forward 5 mm, set it to zero, move forward another 1 mm, then come back 1 mm. The difference you read is the backlash.

Grbl doesn't compensate for it. Beyond 0.1 mm, circles turn oval; tighten the screw's nut before touching the settings. For better placed holes, the window that writes the .nc offers to approach plunges always from the same side.

## Grbl settings

All the board's settings have their own screen, see [Grbl settings, maintenance and log](machines-reglages.md).
