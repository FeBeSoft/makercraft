# Tool sheet and label

The list on the left shows the tools in the store: T number, name, new and usable tools, wear bar. The field at the top searches names, references and suppliers. The **Compact display** box, below the list, reduces the sheet.

The T number is the one in the G-code. It never changes and is never given to another tool, even when the tool is no longer reordered.

## What the sheet says

The **General** tab gives the number of tools in each state (new, in use, worn, scrapped), the probable wear of the one in use and the purchase details. Wear compares the cutting time recorded since it was mounted with the expected life on the sheet: it's an indication, look at the edge before you decide.

The **Machining settings** tab suggests cutting conditions by material for the chosen machine. The **History** tab lists the latest movements.

The *Open / Reserved* switch says whether the tool can be offered to students in student mode.

## Breakage or replacement

**Breakage...** records a breakage or a replacement. The cause you choose feeds the [statistics](outils-statistiques.md). If the number of new tools falls below the threshold, the tool joins the [shopping list](outils-stock.md). **Fit a new one**, in the ribbon, puts a new tool into use.

## PDF sheet and label

**PDF sheet** and **Label** open a full-screen preview. *Print* sends the document to the default printer, *Save...* keeps a copy, *Close* deletes the temporary file if it wasn't used (this can be changed in the Options). The sheet only prints the dimensions known to the tool library.

The label measures 50 x 25 mm. Print it at 100%, without fitting to the page: the T number must stay readable on the box. The QR code holds the number, name and dimensions; it can be removed in the Options.

## Adapting the templates {#adapt-templates}

The documents come from [Typst](https://typst.app) templates: `fiche-outil.typ`, `etiquette.typ` and `fiche-accessoire.typ`. In **Options > Assistants and documents > Sheets and documents**:

1. Choose a **Templates folder**.
2. Click **Copy the supplied templates**. A file that is already there is left alone.
3. Edit the files with a text editor. MakerCraft uses them from the next preview.

A changed template appears on the same page with the **Go back to the original template** button. Your version is then kept beside it, with the `.ancien` extension.

For another label size, change the line `#set page(width: 50mm, height: 25mm, ...)` and the positions that follow.
