# Grbl settings, maintenance and log

## Grbl settings

The **Settings** tab of the Machines workshop reads the board's settings (the `$$` command) and shows them with their name and a short explanation: steps per mm, maximum speeds and accelerations, travel, motor direction, limit switches...

- **Play** reads the board again.
- Clicking a value lets you change it; it is sent to the board (`$n=value`) and recorded in the log.
- **Sauver** (save) stores all the settings in a text file. Do it **before any change**: it's your way back.
- **Restore** sends the settings in a file back to the board, after confirmation.

MakerCraft also compares the settings with the machine sheet (travel, maximum spindle speed) and points out differences. A difference isn't always a mistake, but it often explains an alarm or a badly placed part.

## Maintenance

The **Maintenance and log** tab counts spindle hours, from programs that ran to the end. It reminds you of routine care:

| Care | Every |
|---|---|
| Remove dust from the machine | 10 h or 14 days |
| Clean the collets | 10 h or 30 days |
| Grease the guides and screws | 20 h or 30 days |
| Check that everything is tight | 50 h or 90 days |
| Replace the collets | 500 h or 900 days |

The **Done** button resets the counter for one item. These intervals are a guide for a small hobby machine: those of your machine's manufacturer come first.

## Log

The log keeps jobs (file, time, tools), alarms, calibrations, changed settings, maintenance and reviews. A filter shows a single kind of entry, and the log can be exported as text.

After each finished program, MakerCraft offers a **Summary**: Success, Burnt, Frayed, Melted, Broken tool, Wrong size or Other problem, with a free note. To know what to change after a bad result, see [Bad result: what to change?](cnc-resultat-rate.md).

## Adjustments during the job

While a program is being sent, its card offers live adjustments: feed and spindle in 10% steps, rapids at 25, 50 or 100%. They don't change the file, and the log records them with the job.
