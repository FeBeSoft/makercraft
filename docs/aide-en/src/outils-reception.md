# Receiving a tool

The assistant opens from the Tools workshop, with the **New tool** button. It creates the tool's sheet, puts it in the store with its T number (the one in the G-code) and prepares its printable sheet. The window can be moved with the mouse; the application stays blurred behind it while it is open (this can be changed in **Options > Assistants and documents**).

The light bulb at the top right of each step opens a help bubble that leads to this page.

## The steps

Steps you don't need are not shown: without a purchase, there is no AI step and no “Reference and purchase” step.

1. **Type of tool**. The *Purchase / Already in stock* switch sets the kind of entry. A purchase is described with the catalogue dimensions; a tool already in stock is measured with a caliper (which is the case when you first fill the store). For a purchase, a second switch turns on prefilling by AI. You choose the shape from the list; if it is missing, *Tool not listed? Suggest it...* prepares a message for the MakerCraft team. You can attach a photo (file or drag and drop).
2. **Prefill by AI**. Drag in the link to the supplier's page (.url file or shortcut) or paste it. If a direct request is set up in the Options, the *Send the request* button queries the service. Otherwise, copy the prompt, paste it into your AI, then paste its answer back (or drag it in as a text file).
3. **Dimensions** The fields depend on the shape. The dimensioned drawing uses the codes of the fields (D1, L1, R1...); the field being filled in is orange.
4. **Reference and purchase**. Supplier chosen from the purchase list (*Add...* at the top of the list for a new one), unit price including tax (excluding tax if the option is ticked, with the VAT rate), quantity received. The MakerCraft online catalogue will come later.
5. **Mounting and stock**. The ER11 collet is recommended from the shank diameter. If it is missing from the store, the assistant offers to add it to the shopping list. You also set the number of new tools, the number in use and the reorder threshold.
6. **Check**. Summary, T number assigned and optional personal number (the one engraved or written on the box, for example). *Preview the sheet* opens the PDF sheet full screen: *Save...* keeps it, *Print* sends it to the printer, *Close* deletes it.

## The table of shapes

The shapes and their dimensions come from the assistant's `formes.toml` file. It isn't shown in MakerCraft; here it is for anyone who wants to suggest a shape.

| Code | Dimension | Unit |
|------|------|-------|
| D1 | Cutting Ø | mm |
| D2 | Shank Ø | mm |
| D3 | Tip Ø | mm |
| L1 | Overall length | mm |
| L2 | Cutting length | mm |
| R1 | Corner radius | mm |
| A | Tip angle | ° |
| Z | Number of flutes | |

| Shape | Dimensions entered | Note |
|-------|---------------|----------|
| flat end mill | D1, L2, L1, D2, Z | |
| ball end mill | D1, L2, L1, D2, Z | R1 = D1 / 2, calculated |
| Bull nose end mill | D1, R1, L2, L1, D2, Z | R1 at most D1 / 2 |
| V-bit | A, D1, D3, L2, L1, D2, Z | |
| engraving bit | A, D3, L1, D2, Z | D3 smaller than D2 |
| drill bit | D1, A, L2, L1, D2 | |
| Counterbore | D1, L2, L1, D2, Z | |
| Form cutter | D1, L2, L1, D2, Z | |

Each shape can have rules (for example L2 smaller than L1): the *Next* button stays greyed out and the message is shown until every rule is met.

## Importing a library {#bibliotheque}

**Import a library**, in the ribbon of the Tools workshop, reads tools prepared in another program: a Fusion library (`.tools` or `.json`) or a Vectric one (`.vtdb`). Groups are kept, and the name of the group is added to the name of the tool. The original file is never changed.

You tick the tools to take. They join your personal tools; if you have them in the workshop, a tick box opens a sheet for them in the store with one new tool. Turning tools and probes are left out.

The *Cutting values* step is optional. A file prepared for a large machine gives feeds that are far too high for a 3018: without those values, MakerCraft does its own calculation.

## The PDF sheet

The sheet is produced from a template you can adapt: see [Tool sheet and label](outils-fiche.md#adapt-templates). The paper size, automatic saving on receipt, the file name and the QR code are set in **Options > Assistants and documents > Sheets and documents**.
