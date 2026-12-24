# Control

This screen controls the machine: connection, jogging, work zero, sending the program.

The stop on screen is a **software** stop. If the computer or the cable fails, it no longer works. Always have the emergency stop within reach or, failing that, the power switch.

## Connecting

Choose the port, then connect. The **Emulator** port stands in for the machine: you can try everything with nothing plugged in.

After an alarm, the machine refuses to move. **Unlock** releases it, but its position can no longer be trusted: set zero again.

## Jogging

The arrows move one step per click. Take large steps away from the part, then 0.1 and 0.01 mm to finish. Right-clicking a step changes its value. As long as the zero isn't valid, a long move asks for confirmation.

## The work zero

Bring the tip of the tool to the point chosen in the Stock step, and confirm X and Y. For Z, slip a shim or a sheet of paper under the tool, go down in small steps until it drags, then confirm. The thickness of the shim is subtracted.

After a tool change, only Z has to be set again.

## Running and watching

**Open an .nc...** loads a program, unless it has already come from the Machining step. **Start** sends it line by line. During the job, you can adjust the feed, the rapids and the spindle, as a percentage. A cutter that squeals often needs less spindle speed, not less feed.

The **Live machine** window keeps the position, the progress and the stop visible while you work in another workshop.

## Changing tools during a program

At the pause, the spindle stops, the tool rises to at least 20 mm above the spoilboard, then goes to the corner of the table. It never comes down by itself. This move needs a valid table zero: without one, the machine stays where it is and you move it away with the arrows.

Fit the tool, come back above the part, then **Set Z again**. X and Y are kept. **Resume** brings the tool back to its place, height first, and the program goes on.

If the program is written in relative coordinates, MakerCraft could not find its way back: the banner then asks you not to move the machine.

## Stopping

**STOP** slows the machine down, waits until it is still, then stops the spindle and clears the board. The position is kept. A second press cuts at once, without waiting: the table zero must then be set again.

While a program is running, **Disconnect** is greyed out, and closing MakerCraft offers to stop the machine before quitting.

## When something goes wrong

- **Line refused**: the machine pauses and the window shows the line. Stopping is the safest choice. Going on skips the line, and what follows may cut in the wrong place.
- **The board no longer answers**: nothing more is sent. The machine may still finish what it has received, so switch off its power.
- **Lost replies**: sending freezes, because there is no telling what the board has received. Press STOP, check the USB cable and anything that may disturb it (spindle, vacuum cleaner), then resume at the line you want.
- **The board has restarted**: its position is lost, set the zeros again.
- **Calibration correction impossible**: the program does not start. In pupil mode, only the teacher can run it without the correction.

## Resuming a stopped program

**Resume at...** starts again from a chosen line. Before continuing, MakerCraft reads everything that comes before to recover the position, feed and spindle speed. **Start of the pass** goes back to the last rapid move, which avoids a mark on the part.

Coolant and spindle are switched back on if they were running at that point. Read the sentence that describes what the machine is about to do. A hard stop may have lost steps: check the work zero before you go on.

## The camera

The picture from a camera appears next to the 3D view, with **3D + cam.** The **Camera** and **3D + cam.** tabs are always active: the first time, they offer the cameras plugged into the computer, and your choice is kept for this machine. You can change it in the machine sheet:

- a **USB camera** plugged into the computer, from the list under the **USB camera** button;
- a network camera, by its address. An old phone with an IP camera app will do, or an ESP32-CAM board. Cameras that ask for a password are not supported.

MakerCraft records no pictures. The USB camera stops a few seconds after you leave the view, and its light goes out. If it doesn't open, close any other application that is using it.

The picture lags slightly. It does not replace someone standing near the machine.
