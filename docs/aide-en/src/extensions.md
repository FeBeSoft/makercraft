# Extensions

MakerCraft is made of several modules: machine control, drawing, 3D, toolpath calculation, project reading. Each one provides a few separate commands, handy for examining a file or understanding a message from the machine. You don't need them for everyday machining.

In **Options**, each extension has its own page. There is nothing to install: they come with MakerCraft.

## Running a command

1. Open **Options**, then the extension's page in the left column.
2. Click **Run...** next to the command.
3. Fill in the parameters and click **Run**. The result appears below.

Parameters are written in JSON: names in quotes followed by their value, all inside braces. A command with no parameters keeps `{}`. In a Windows path, double each backslash: `C:\\Projects\\plate.mkc`. The decimal separator is always a point.

To read the message "error 22" from your machine, run **Explain an error** with:

`{"code": 22}`

## Keeping the commands at hand

**Options > General > "Extensions" menu** adds a menu to the top bar with every command sorted by subject. It is hidden at first.

## The commands

| Command | Parameters | Result |
|---|---|---|
| `machine.info` | none | Supported boards and possible connections |
| `machine.ports` | none | Serial ports of the computer |
| `machine.parse` | `{"line": "error:22"}` | Reply from the board, decoded |
| `machine.error` | `{"code": 22}` | Meaning of a Grbl error |
| `machine.alarm` | `{"code": 1}` | Meaning of a Grbl alarm |
| `machine.setting` | `{"id": 110}` | Meaning of a `$` setting |
| `machine.jog_line` | `{"x": 5, "feed": 600}` | Jog line, shown but not sent |
| `mkc.info` | `{"path": "..."}` | Contents of a MakerCraft project |
| `dao.info` | none | Version of the drawing engine |
| `dao.dxf_info` | `{"path": "..."}` | Contours, layers and size of a DXF |
| `cao.info` | none | Version of the 3D engine |
| `cao.step_info` | `{"path": "..."}` | Parts, volumes and dimensions of a STEP file |
| `c2d.info` | `{"path": "..."}` | Contents of a Carbide Create project |
| `cam.c2d_info` | `{"path": "..."}` | Toolpaths and duration of a Carbide Create project |
| `cam.c2d_gcode` | `{"path": "...", "out": "..."}` | Writes the project's G-code to the `out` folder |

`cam.c2d_gcode` is the only command that writes files. Without `out`, they go next to the project. `"single": true` puts everything in one file, and `"preview": false` skips the preview.

No command moves the machine.

## On the command line

The source code also contains `makercraft-cli`, for scripts. It only knows the `machine` and `cam` commands. `makercraft-cli list` shows them, `makercraft-cli run machine.error "{\"code\": 22}"` runs one. It is not shipped with MakerCraft: you have to compile it.
