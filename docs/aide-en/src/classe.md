# In class

MakerCraft has three modes. In maker mode, everything is allowed and nothing mentions a class. Teacher mode (**Teacher**) gives the same rights, plus class management. Student mode (**Student**) simplifies the ribbon, only offers the tools opened to students (the “Students” box in the Tools workshop), locks the speeds and keeps the machine sheet read only.

You choose the mode in **Options > Usage mode**. The “Maker only” switch removes the whole teacher and student side from the interface. It is on to begin with: turn it off to choose the teacher or student mode.

## Setting the password

Without a password, anyone can change mode. With a password, MakerCraft opens in student mode on that computer, for every Windows account. The **Student mode** button, at the top right, lets the teacher switch to teacher mode; student mode comes back on its own after ten minutes without activity (the delay can be changed), unless a job is running.

To get maker mode back on a protected computer, choose **Back to maker mode** in the **Teacher mode** menu or in **Options > Usage mode**, then enter the password. Protection is suspended for every Windows account on the computer, and nothing is erased. **Restore protection**, in the same place in the options, turns it back on with the same password.

After three wrong passwords, you have to wait before trying again, and the wait doubles with each failure.

The setting is stored in `C:\ProgramData\FeBe\MakerCraft\classe.json`. The password is not in it. To set up a whole room, the **password** page of the **My class** window saves this file, ready to be copied to the other computers.

> **Lost password.** An administrator of the computer deletes `classe.json`, then the teacher sets a new one. The old log and the old student list can then no longer be read: they were encrypted with the first password.

This protection holds when the teacher and the students each have their own Windows account. If everyone works in the same one, a student who knows the folder can delete the file.

## The student list

It comes from a CSV file with four columns: Windows account, surname, first name, class. Excel saves this format directly. MakerCraft then recognises students by the name of their Windows account.

The list stays encrypted on the teacher's computer. You can show it to students so that they tick their teammates: the names can then be read from every account on the computer.

## Handing in work

The student opens **Student mode > Hand in my work**, names the project, lists their teammates and sends it. The project goes to the teacher's `Classe/Depots` folder, through a file drop share link on the Nuage or through a shared folder on the network. With a file drop link, students can't see each other's work.

[Storing projects in the Nuage](classe-webdav.md) explains how to prepare that space.

## The queue

In **Teacher mode > My class**, “Collect hand-ins” adds new work to the queue. The teacher opens a project, checks it, approves it or sends it back to be reworked, then sets the running order. MakerCraft adds up the machining times and the part changes, and shows what fits in the lesson.

A student can also prepare a program in the Machines workshop. The **Start** button then asks for the teacher's password, which is valid for that one run.

## The log and students' data

The log records who handed in, got approval for or machined what. It is encrypted and kept on a rolling basis, three years by default and four at most. It can be exported as CSV.

At the end of a unit, “Delete the data” removes the log, the queue and the list of one class or of all of them. Projects stored in the Nuage stay there; it is up to the teacher to delete them.

MakerCraft sends nothing to its author. The data stays on the computer and in the space chosen by the teacher.
