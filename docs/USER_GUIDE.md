# BimmerStein Tuning Suite · Rust Preview

This guide covers Rust Preview 0.2.0 Beta 5 for Windows. All new development is in Rust. The Python edition is deprecated.

**Moving from Python?** Install Rust in a separate folder. You can keep both editions installed. Rust uses its own settings, does not import Python settings automatically and cannot load Python plugins. Add your XML or XDF files in **Definition Manager** before opening a ROM.

Run the installer matching your Windows architecture and launch the Rust Preview from Start, or extract the entire Windows x64 portable ZIP and open the editor from that folder. Windows 10 and 11 use the installed Microsoft Edge WebView2 Runtime. The experimental Windows 7 SP1 installers include WebView2 109 and require the Universal C Runtime. Setup shows the destination before installation and reuses the existing folder on upgrades. For direct FTDI access, use a driver library matching the application's architecture.

Work on copies and keep a backup of each original BIN and its definition. DS2 logging is read-only. Testing has covered replay and simulation. Physical adapters and vehicle communication remain unverified. The editor does not flash ECUs.

Open **Help → User Manual** for a searchable, offline copy of this guide. Jump to a topic or enter several words. **F1** in the editor shows shortcuts and tips for the active window. In the separate Logger window **F1** controls recording. Choose **?** there for help.

## Open the right ROM

1. Start `BimmerStein-Tuning-Suite.exe` for an empty workspace. To try generated examples, run `.\BimmerStein-Tuning-Suite.exe --demo` from PowerShell in the application folder. The examples disappear on exit.
2. Press **Ctrl+O**. On first use, add your XML or XDF files in **Definition Manager**. Drag to reorder, or use **Move up** and **Move down**. The highest priority file goes first. Check the file status and choose **Continue to Open ROM…**. This saves the list and opens the ROM picker. You can also choose **Definitions…** on the welcome screen to save the list with **OK** without opening a ROM.
3. Choose one or more images (`.bin`, `.hex` or `.rom`). Subsequent opens use the saved library. When more than one XDF matches or no definition matches, review the choices. Select a definition only if you know it applies to that ROM. For a one-time choice, use **File → Open with options…** to select a specific definition and image. XML can take an explicit **XML ID** and **Frame size in bytes**.
4. Review **File → Definitions and ROM properties…** for identity, checksum status and warnings. Check whether the definition was matched automatically, selected from the library or specified directly. Confirm family, software version, dimensions and units. Size alone cannot identify a calibration. Generic XDFs may lack an identity check.

**Read-only inspection** opens a matching XML definition that declares an unsupported checksum method. The editor checks the identifier, size and table addresses, then locks every table and disables Save, Save As and Save Copy As. Check the method in ROM properties. To edit with a supported definition, close and reopen the image. A forced match cannot enable this inspection mode. A conflicting known checksum family still prevents opening.

**MS43** requires a matching 512 KiB full BIN to export a 64 KiB partial. Choose it on open or through **File → Select checksum reference…**. Use a full read from the same program revision. Matching identifiers alone cannot prove the programs are identical. The reference stays unchanged.

Use **File → Definition Manager…** to update priority. **Apply** saves the current order. **Cancel** discards changes since the last Apply. Removing a row leaves the file on disk. The new order applies when you open a ROM or press **F5** on a library document.

If two files have the same name, compare the folder names under each entry. Select a file to view or copy its full path below the list.

If the list differs from your saved library, check the **ECUEDITOR_DEFS** environment variable. On Windows its semicolon-separated paths take priority at startup. Saving unrelated settings leaves your saved list intact.

You can also drop images onto the editor, choose a recent file from the welcome area or use **File → Reopen closed ROM**. Opening the same path returns its existing document with your edits intact. Use **F5** to reload from disk. The R number identifies the ROM for this session. For duplicate filenames, check the folder suffix and hover for the full path.

The ROM tree groups parameters by section and category. When Partial BIN and Full BIN contain the same bytes, the parameter appears under the preferred section. Identically named tables at different addresses remain separate. Search by name, category, description or address. The tree starts with literal text, including parentheses. Turn on **Regular expression** for a pattern. If a search returns nothing, check the search scope, active filters and user level. Open **View → Go to Table…** with **Ctrl+K** to search across ROMs. Use the arrows and **Enter** to open a result. Click the close button or press **Esc** to leave the search. Check **View → User Level** if something is missing.

Hover over a parameter to see its full name and any description from the definition. Star parameters to build **Favorites**. **Recent** helps you revisit a parameter. **Modified** shows tables whose bytes differ from disk, including changes through shared addresses. Each group remembers which branches you collapsed. Searching temporarily expands matches.

Star related scalars and choose **Pinned scalars** to edit them together for the selected ROM. Each retains its own Undo history. Press **Enter** to apply a pinned value or **Esc** to cancel its draft before switching tables.

## Arrange the workspace

A new profile starts empty in **Automatic**. Open a table, then a second parameter or chart. The editor distributes the available space as windows open and close. An existing free-positioning workspace now appears as **Freeform**. **Map Studio** is the separate tool for editing and resampling values.

- Choose **Layouts** or **Window → Arrange windows…**. Try **Table + graph** for a map and its plot, **Two columns** or **Three columns** to put matching table names first, or **Main + two** for one large editor and two references. Side by side, Stacked, Four panels and Two + one offer other splits. Star frequently used arrangements to move them to the front.
- Drag a title to swap positions in an arrangement. Drag a shared divider to resize neighbors. Double-click a title to maximize temporarily and again to return. When a pane is too small for a usable grid, click its labeled tile to expand it. Use **Restore previous** to undo an arrangement change. In **Freeform**, drag the title to move a window or an edge to resize it. **Tile** and **Cascade** give you other starting positions.
- Enter a layout name and choose **Save layout**. Selecting the saved name applies the arrangement. Select a different ROM and choose **Open group** to reopen matching parameters there. Check the status for skipped windows. Layouts store organization and parameter identities. Save the ROM separately to keep edits.
- Click **Freeform** or press **Ctrl+Alt+1** again to return to your previous layout, including pane order and divider positions. Windows you closed stay closed. If you started in Freeform, the first return uses **Automatic**.
- **Ctrl+Alt+2** pairs windows and **Ctrl+Alt+3** toggles Focus. Use **Window → Pair with…** to choose a second window. The windows can belong to the same BIN. **Paired · Layout only** means that no values are being compared. Use **Ctrl+Tab** and **Ctrl+Shift+Tab** or the Window list to switch. **Ctrl+F4** closes the active window. **Close All Windows** keeps the ROMs and their applied edits open.
- **Ctrl+P** searches commands, shortcuts, math tools and arrangements. Use **Alt** with a menu initial, then arrows, **Enter** or **Esc**. On narrow screens use the **ROMs** and **Inspector** buttons for the side panels.
- With docked panels, use **View → Panel widths** to widen or narrow the ROM list or Inspector from the keyboard. **Reset panel widths** restores both defaults.

### Appearance and scale

In **Edit → Settings…**, choose Dark, Light, System or High contrast. **Interface text** sizes the controls. **Base Value Font Size** sets numeric text in points. **Table Density** changes spacing. The editor remembers dock widths, normal window size, layout, parameter level, inspector and color preferences. If settings cannot be parsed, the editor starts with defaults and reports where it kept the unreadable settings. If it cannot preserve the file, it leaves it in place and reports the save failure.

Numeric tables open with **Fit** active. It adjusts to the pane as you resize it and can enlarge the grid to 140% of your preferred size. Choose **+**, **−** or **Ctrl+mouse wheel** to hold a manual zoom. Click the percentage or press **Ctrl+0** for fixed 100%. Choose **Fit** beside the percentage or **View → Fit table to window** to resume automatic sizing. Saved layouts keep the zoom choice for each table.

**Fit · scroll** means the grid has reached its minimum readable size. Scroll to reveal whole cells, double-click the pane title to maximize it or use **Focus** (**Ctrl+Alt+3**) to temporarily hide the side panels. Unit captions sit outside the numeric labels. Hover over a breakpoint to see its unshortened value.

## Edit and verify

Click a parameter in the ROM tree or press **Enter** on it to open its table. Repeat to close that table, even if it’s minimized or behind another window. Applied edits stay in the ROM and a separate graph stays open. To bring an open table forward, use its tab or **Ctrl+K**.

Click a cell or Tab into the grid from the description. Follow the highlighted row and column to the active breakpoints. The outlined cell drives the inspector. Clicking a ROM name, section or category selects that ROM for **Save**, **Reload** and **Close file**, even if the visible table belongs to another ROM. Finish any cell edit first. Check the R number and filename in the toolbar before saving.

| Task | Controls |
| --- | --- |
| Move in a grid | **Tab** and **Shift+Tab** wrap between rows. **Home** and **End** go to the row edges. Hold **Ctrl** with an arrow to move the cursor without changing the selection, or with **Home** and **End** to reach the first and last cells. From the top or left edge, use **Alt+Up** or **Alt+Left** to reach a breakpoint. |
| Edit a value or editable breakpoint | Double-click or press **F2** to see the unrounded value. Leaving without typing preserves every selected cell. Typing a value, even the one shown, fills the selection in one Undo step. **Enter** commits, **Tab** commits and opens the next cell, **Shift+Tab** goes back and **Esc** cancels. **Ctrl+S** includes the pending edit. Choose a named state for a switch. For a bitwise switch, toggle the named checkboxes. Undo steps through the changes in that group. |
| Select or copy | Drag or use **Shift+arrows** for a rectangle. **Ctrl+click** toggles individual cells. **Ctrl+A** selects all data cells. **Ctrl+C** copies selected values, marking gaps with `x`. **Ctrl+V** pastes a block from the upper-left selected cell. **Ctrl+Shift+C** copies the complete table in defined units, including numeric axes. Pasting that whole table includes its breakpoints. **Edit → Copy as → Copy with axes (scaled)** labels a selection for spreadsheets. Keep the `[SelectionAxes]` corner when pasting it back. Only the selected values are pasted, in defined units. The dashed outline marks the last paste, including unchanged destinations. Gaps stay untouched. |
| Change a selection | **Page Up/Down** uses the fine step. Hold **Shift** for the coarse step, or use **+** and **_**. In raw mode these steps are 1 and 2. Enter a Math operand and use **\*** in the grid to multiply. In small windows open **Set / Math…** for these controls. |
| Check storage | **Scale** switches between defined units and **Raw Value**. **Cell Inspector** shows the defined value, raw value, definition address and file offset. The two addresses can differ. Locked fields and fixed axes stay read-only. Shared addresses can affect several tables. |
| Undo or restore a selection | **Ctrl+Z** and **Ctrl+Y** use the active table’s history. Right-click the selected cells or an editable breakpoint and choose **Revert selection** to restore Original. This counts as one undoable edit, even for nonadjacent cells. |
| Restore a whole table | **Edit → Set revert point** sets Original and the change markers for this table and its axes. Edits still need saving. **Ctrl+Shift+Z** restores the whole table to the revert point or saved values. Setting a revert point and reverting the whole table both clear this table’s Undo and Redo history. Saving clears revert points. |
| Change the heatmap | Use the selector beside the color legend or Settings. Choose Classic Rainbow, Viridis, Inferno, Cividis or BimmerStein. Turn off **Color table values** for an unshaded grid. |

**Raw Value** accepts whole decimal numbers and hexadecimal with a 0x prefix. A defined hexadecimal field accepts hexadecimal with or without that prefix. Direct editing and **Set to** use the same interpretation. Extra decimal places can expose the smallest stored increment. Check the unit beside a scalar.

Choose **Bits / Hex…** on a scalar or one-cell integer table, or right-click one integer data cell. Type hexadecimal or binary digits, or click individual bits. Bit 0 is on the right. Check the raw decimal change before choosing **Apply**. Signed fields use two’s complement. The editor keeps the defined byte order. **Ctrl+Z** undoes the edit and **Save** writes it to the file. Apply or cancel a pending bit edit before closing the editor.

For switches, choose a named state or toggle a named flag. Expand **Raw bytes and bits** to inspect the patterns and see which bits changed from disk. Focus a bit to identify its position. Toggling a named flag preserves unnamed bits.

The inspector shows **Selection** counts, minimum, maximum, mean and sum. Expand **Edit history** for operations and byte counts or **Shared storage** to find other parameters using these bytes. A revert point changes the comparison baseline. The saved file remains the basis for the unsaved indicator.

Drag past a grid edge to reveal more cells. Right-click inside a selection to keep it or outside to select a single cell. Switching windows keeps each grid’s selection.

**Ctrl+C** identifies raw and scaled selections so they keep their meaning if you switch display modes before pasting. Copy scaled values for Studio and the transfer editor. **Edit → Copy as** also offers plain spreadsheet formats. For plain text, check the destination scale and starting cell before pasting. Review the pasted footprint and any skipped or limited cells.

### Work on a selection

Choose **Edit → Edit selection…** or find an operation with **Ctrl+P**. In the operand field, press **Enter** to preview what the table can store. Check the counts of changed, rounded, limited, skipped and unchanged cells. Press **Enter** again or choose **Apply** to make the change in one Undo step. **Cancel** leaves the table alone.

- **Interpolate each row** or **Interpolate each column** uses opposite ends of the selection. **Interpolate between corners** fills the rectangle from its corners. **Shift+I** is the direct shortcut.
- A linear ramp uses your start and end values. Copy the first row down or the first column across to repeat a pattern. Use a continuous rectangle for these operations.
- **Clamp to range** limits the extremes. **Normalize to range** stretches the selection to the specified bounds. Use a low strength for a first pass with **Smooth selection** or **Blend edges**.

### Explore a curve or surface

Turn on the chart from a numeric table. Clicking a point selects the corresponding grid cell. On a 3D surface the keyboard stays with the chart, so **+** zooms in. Click the grid to resume cell editing. On a surface, left-drag to orbit, middle-drag to pan and scroll to zoom. With the plot focused, use arrows, Shift+arrows, +, − and **Home**. Each chart retains its own camera. **Link cameras** coordinates multiple surfaces.

Choose a camera angle or inspect the active row or column as a curve. The circular arrow resets the camera. The pencil toggles **Edit points**. In small tiles, open **View options** with the sliders button to reach the camera, reference layer and point editing.

Use **View options** to switch projection, choose **Smooth**, **Flat** or **Wireframe**, and toggle **Grid lines**, **Stepped**, **Flip X** and **Flip Y**. Changes appear as you make them. Close the panel with **Esc**, the close button or a click outside.

The surface marks individual breakpoints and fits numeric labels to the available space. The small square markers follow the selected column and row. On a folded MAF map, row and column labels can be approximate. When a matching voltage curve is available, use the **Voltage** readout and the row or column slice to check the selected point.

A steep drop at a far corner can be hidden behind nearby values. Choose **Top** and **Orthographic** to line up the breakpoints with the grid. Click the corner, check its value in the readout and inspect the active row or column before changing anything. **Front** and **Side** show the height against one axis at a time.

Use **+ Original** for a reference overlay or **Δ Original** for differences against the current revert baseline. A comparison source adds its own choices. To make a graphical change, enable **Edit points** on a value layer and drag a point vertically. Check the snapped value. **Esc** cancels before release. Releasing commits one undoable change. Closing the grid leaves its chart available. Open the same table again to reconnect them.

### Save and recover

- **Ctrl+S writes the selected ROM in place**, including a valid pending edit. **Ctrl+Shift+S** opens Save As. Choose a new or existing file. The selected destination becomes the current ROM. Choose a path separate from other open ROMs. While a full BIN is attached as a checksum reference, every open ROM is blocked from writing to that file, including the full BIN itself.
- A valid draft on the selected ROM is committed before the file picker or write. Canceling or encountering a write error leaves the change in memory. Retry Save or use **Ctrl+Z** to undo the edit. An invalid draft remains in the field for correction.
- **Checksum pending** means the current edits have yet to be checked. The editor finalizes supported checksums when you save. A checksum mismatch can therefore change bytes outside the edited table. **No checksum method** means the copy has no checksum verification. Check the result independently.
- **Save Copy As…** writes a separate copy and reports its checksum status. Your original path and unsaved state stay in place. **Save All** writes modified ROMs in sequence. If a write fails and there are more files, choose **Stop saving** or **Skip and continue**. A skipped file stays open with its unsaved edits. Check the counts when saving finishes. Closing or installing an update waits until you resolve those files. A draft on an unchecked ROM stays separate when you retry or save a copy of the failed ROM. Inspection references are temporary and cannot be saved.
- Click the checksum status to inspect regional details. Save, Save All and save-on-close recheck each destination. If a file changed on disk, use **Save Copy As…** to keep both versions, **F5** to reload or **Save As…** to confirm a replacement.
- **F5** rereads the selected BIN and definitions. Explicit opens keep their definition and frame choice. A successful reload clears that ROM’s history, reopens compatible windows and reports incompatible ones. Choose **Keep editing** or **Discard and reload** when prompted. Canceling a definition choice keeps the open ROM intact.
- **Ctrl+W** closes the selected ROM. **Ctrl+Q** exits. Review all modified documents and check the ones to save. **Save selected and close** discards unchecked changes. **Discard and close** discards all unsaved changes. Choose **Keep editing** to go back. Check for local Studio changes and an active recording before closing. Retain your own backups for recovery.

## Compare and preview

Open **Compare → Compare BINs…**. Choose **Compare files…** to compare two BINs on disk without definitions or open ROMs. Pick the left file, then the right file. The read-only snapshots stay outside the ROM tree. Select both files again to see subsequent disk changes. A dash means a byte exists on only one side.

With two or more ROMs open, the dialog starts with the current ROMs, including unsaved edits. Use **Open ROMs** to return from a disk comparison. Choose the two ROMs and press **Compare**. A warning appears if you select the same BIN twice. Use **Differences** for changed parameters, **One side** for missing names on either side or **Parameters** to include matching values and breakpoints. **Bytes** pages through differences by file offset. Files with different layouts can contain equal tables.

In **Bytes**, right-click a value or press **Shift+F10** on a focused cell. **Copy cell** copies the displayed text. **Copy row** includes the file offset and both byte values. **Copy page** includes column headings and only the current page. Rows use tabs between columns.

Click a matched name to open the pair. Check the destination and source before copying. Use **Reverse pair** to make the other ROM the destination. The arrows move to the previous or next difference.

Use **Compare ▾ → Show Local Changes** to check edits against the saved values or the last revert point. Blue marks decreases and red marks increases. A neutral grid marked **No local changes** means the table matches its local baseline, even if another BIN differs.

**Previous difference** and **Next difference** visit only changed cells and breakpoints while this view is active. Find the arrows beside **Compare** in a single table or in the comparison bar for a pair. The counter shows your position among the changes. Toggle **Show Local Changes** again to return to the previous pair or table overlay. **Clear overlay** removes both local and table overlays.

Use **Compare To Table…** to pick another table from this BIN or any open BIN. Filter by name or section. **Show all shapes** enables mismatched sizes. The current table stays disabled. The comparison matches cells by position. Check breakpoints and units before interpreting it. When units are incompatible, inspect the source and destination separately. A striped cell can mean a missing reference or an undefined percentage. Click it to read the explanation under **Overlay** in the Inspector.

For a side-by-side comparison, open corresponding tables in two ROMs. Activate the destination, choose **Compare → Pair matching tables** and verify **Active** and **Source**. Changing Source replaces the opposite table. Clicking the other table makes it the destination. Use **Review import…** to check the proposed values before copying.

- **Shared scale** gives matching numeric grids a common zoom, column widths and color range. Choose **Fit** in either window to fit both grids together. Turn off **Shared scale** to zoom each map separately.
- **Link selection** highlights the corresponding row and column in both maps. Scroll either map to follow the same area in the other, even at different zoom levels. Turn off **Link selection** to scroll independently.

Choose **Values**, **Absolute** or **Percent** in either Compare menu or the paired **Show** selector. Each cell keeps one line and the grid stays the same size. **Values** shows the active table with direction markers. **Absolute** shows current minus reference. **Percent** divides that difference by the magnitude of the reference and multiplies by 100. For 30 compared with 20, the three views show **30**, **+10** and **+50%**. In a pair, **Show → Source** displays the other BIN’s values. Editing and copying still use the active table.

Narrow cells can round a number or show only its sign. Hover or select the cell to see the current value, reference and both differences in the tooltip or Cell Inspector. **From zero** (shortened to **n/a** or **∅**) means a nonzero change has no percentage baseline. **—** indicates a missing reference. The Inspector separates **Local Δ** from **Source Δ**.

To copy values, activate the destination and choose **Edit → Import into active table…**. Choose another open ROM or **Open donor BIN…**. If several XDFs match, check the full paths and confirm the definition for the donor. If there is no automatic match, a generic XDF that fits the file can be selected explicitly. Verify that it describes the donor calibration. A browsed donor stays outside the ROM tree. Filter by calibration name or category.

Review **Donor**, **Current**, **Result** and **Difference**. To restrict an import to a region, select the cells in the destination first and enable **Selected cells only**. Check any axis changes separately. Each tab keeps its own zoom. Choose **Fit** to size the table to the available space or click the percentage to return to 100%. If **Fit · scroll** appears, scroll inside the preview.

**Exact breakpoints** requires equivalent grids. **Values + axes** copies breakpoints and repeats edges where needed. **Keep current axes (resample)** interpolates at destination breakpoints and accepts larger donors with compatible numeric axes. Equivalent spellings such as kg/h and kg/hr match. Different scales such as kg/h and g/s require conversion before import.

On **Result** and **Difference**, a diamond marks a value held at the donor boundary. An exclamation mark indicates a data value limited to the destination’s storage range. Both marks include cells that already match the stored result. Tab to the first marked cell, then use the arrow keys to inspect each one. The arrows beside the limit count jump between limited cells and show the requested and stored values.

Check the direction, rounding, limits and shared fields before choosing **Import** or **Import with limits**. Breakpoints outside the destination’s storage range still prevent copying axes. **Ctrl+Z** undoes the import together.

Right-click a cell or use the table's **Edit** menu for editing and clipboard commands. Wide tables show action buttons. **Shift+I** interpolates a rectangle. A filled rectangle also works when selected with Ctrl+click. Gaps exclude rectangle-only operations.

### Map Studio

Open a table and press **Ctrl+Shift+M**. Map Studio starts with a working copy of that table.

1. Choose **Edit cells**, **Resample axes** or, for an eligible 256-value table, **MAF scaling**. Double-click a cell to edit it. To change a block, drag to select it and choose **Set value…** or **Adjust**.
2. Choose **Preview**. Select a cell in **Result** to compare its original, source and proposed values. **View differences** shows the changes across the map. **Back to result** returns to the editable preview.
3. Choose **Apply to table** to update the editor. Save the ROM separately. If you are comparing layers, Apply always uses Result.

When data exceeds the range of a table, Studio shows the closest value it can store. Select the **limited** count to visit each affected cell. Check **Requested** against **Stored** and review the highlighted cells before applying. Ordinary rounding has its own count. Invalid numbers and invalid axis changes still need correction. Use **Ctrl+Z** in the editor to undo an applied result as one change.

Right-click a cell or press **Shift+F10** on the focused cell. Inside a selection, the menu works on that selection. Outside it, **Copy cell** copies just the clicked value. Opening the menu or pressing **Esc** preserves your selection. On editable layers, **Adjust** opens the arithmetic commands. **Undo** and **Redo** use the active layer’s history.

In **Split view**, right-click the reference grid to copy its own values and axes, or choose **Switch to this layer**. From the keyboard, focus the reference layer’s **View** button and press **Shift+F10**. Difference, heatmap overview, locked grids and MAF scaling previews offer read-only commands.

Studio opens at the active table cell. Highlighted headers follow that point in both panes of **Split view**. Select the cells to adjust in Studio. The highlighted headers alone do not select cells for editing.

Maximize Studio or hide the tools for more room. Each layer starts in **Fit**, which can enlarge the grid to 140%, and keeps its own manual zoom. Click the percentage for fixed 100%. When **Fit · scroll** appears, scroll to read the remaining values. Choose **Heatmap overview** to inspect the shape and move the selection without editing. Return to **Grid** to see the numbers and edit cells.

In Map Studio and MAF scaling, use the **Plot** selector for **Surface**, **Row** and **Column**. Return to **Surface** after inspecting a slice to keep your camera angle.

**Split view** compares Source and Result on one color scale. Studio uses the wider label or value in each column to align both grids. It stacks the grids when that makes the labels larger. Scroll either grid to follow the same cells in both. **Link selection** stays on in Split view. In a single grid, you can turn it off to keep separate selections for each layer. **Difference** centers its scale on zero.

Select cells with Shift or Ctrl, then type a value, press **F2** or paste a block into **Source**. For a whole table with breakpoints, include the header and check the shape. Correct an invalid draft in place or press **Esc**. **Reload Source** returns to the current main table.

Under **Resample axes**, choose **Detect Padding** to find the active region or select a rectangle and choose **Use Region**. **Use full source** clears the captured region. **Expand to Full Grid** generates a preview with evenly spaced points across the region using the existing number of breakpoints. For custom spacing, edit the target axes and choose **Preview**.

You can edit the generated **Result** using the same controls. Values round to the table’s storage scale. Repeated breakpoints share an edit. Red marks an increase and blue marks a decrease from the generated values. In **Difference**, choose **− Original** to subtract the starting table or **− Source** to subtract the local Source. The difference grid is read-only. Check the separate counts for changed cells, changed breakpoints, extrapolation and rounding.

Select cells on **Source** or **Result**. Use **−** or **+** beside **Fine** or **Coarse** in the toolbar above the grid. With the grid focused, press **Page Up/Down** for a fine step or hold **Shift** for a coarse step. The toolbar shows the requested step and storage resolution on hover. A step smaller than one stored count moves by one count unless the value is at its limit. Check the resulting value in the grid.

Use **Set value…** for a fixed value or **Adjust** for arithmetic, percentages or interpolation. Use `+` and `_` for coarse increase and decrease. Press `*` to multiply. Each stored change takes one local Undo step. Adjusting Source clears Result even when rounding returns the original value. If you edited Result, choose **Keep editing** to preserve it. The repair and smoothing review explains when **Update Source** clears Result. Adding zero leaves Result intact.

For **Adjust → Interpolate Selection**, select a continuous row, column or rectangle. Studio uses the active layer’s breakpoint spacing between the endpoints or four corners.

A dot in the upper-left corner marks a point outside the source range after resampling. In MAF scaling, a dot marks negative flow set to zero. Hover over a marked cell or move to it with the arrow keys to see the reason. A solid warning outline indicates that a value was limited.

On **Source** or **Result**, choose **Find anomalies** to mark suspicious values with diamonds. Step between them and inspect each in context. **Repair selection** works on the highlighted cells. **Smooth table** or **Smooth curve** offers a strength control and a whole-grid preview.

In the review window, **Proposed** shows the new values and **Difference** compares them with the active grid. **Cancel** keeps your values, selection and any existing Result. **Update Source** or **Update Result** updates only that layer in one local Undo step if values changed. A new Source proposal may clear Result. Choose **Preview** to regenerate it.

Right-click a review cell or press **Shift+F10** to copy its value or the active **Proposed** or **Difference** table with its axes. Copying preserves numeric precision and leaves the proposal pending. In both this review and **Compare BINs → Bytes**, use the arrow keys to move, **Ctrl+C** to copy a cell and **Ctrl+Shift+C** to copy the table or current byte page.

**Ctrl+Z** and **Ctrl+Y** apply to the active layer. If you change the target breakpoints, the previous preview remains available until you recalculate. **Restore axes** returns to the reviewed breakpoints. **Replace result** recalculates from Source and discards any manual edits to Result. Resolve a pending axis draft before applying. When asked about replacing an edited result, **Keep editing** returns to your work. Expanding a grid also asks before removing hand edits. When one axis is fixed, only the editable axis expands.

Check the values and breakpoints before choosing **Apply to table**. Studio stays open on a fresh **Source** with your zoom settings. Each Apply clears the local history. Changed values and axes share one Undo step in the main editor. An unchanged result adds no step. Close Studio or press **Esc** to use the main editor’s Undo.

In the grid and resampling tasks, **Ctrl+S** saves the editor ROM. Choose **Apply to table** first to include the current preview. Unapplied Studio edits stay local. Closing Studio keeps changes already applied to the table.

### Manage MAF transfers

**Open catalog…** and **Import…** both show **Review transfer import** before merging a v1 JSON file. Check the valid, invalid and duplicate counts. The first valid entry for each ID wins. Skipped rows show the reason. Existing IDs stay unchanged unless you select **Replace**. **Import** updates the working list. **Cancel** keeps the previous list. Save in the transfer manager to keep the new catalog in your profile.

Right-click the grid in **MAF scaling** and choose **Manage transfers…** to open the catalog. In the transfer manager, right-click or press **Shift+F10** to edit, copy, paste or undo changes to the current transfer. **Save** stores catalog changes separately from the BIN.

**MAF scaling → Transfer source** and **File → MAF Transfer Functions…** use the same catalog. Opening it leaves your profile unchanged. A saved catalog takes priority, even if you saved an empty list.

In **MAF scaling**, **Open catalog…** lets you select a transfer file. Canceling the file picker or opening an invalid catalog keeps your current settings and preview. The row and column curves use the voltage at each selected breakpoint. The MAF grid shows at least four decimal places so a value such as 1.5000 lines up with 0.9375. Hover a cell to see the underlying value.

**Destination** identifies the table and its dimensions. **Definition voltage axis** uses the table's voltage breakpoints or those of a matching curve stored at the same addresses. **Standard voltage axis** is used for pasted and catalog transfers and as a fallback when the destination has no defined voltage curve. The grid shows the full voltage range above the table. Read the selected point's voltage below it. Switching between **16 × 16** and **256 × 1** keeps the same point. Adding the rounded row and column labels can give the wrong voltage.

Choose **File → MAF Transfer Functions…** to search the catalog. **Duplicate** creates a separate entry. Change **MAF name** to rename it. **Import…** merges a v1 JSON catalog by ID. **Export…** writes a catalog copy. Check the inside diameter in inches and all 256 flow values in kg/hr. Choose **Curve** and a second transfer to compare shapes at their own voltage breakpoints. Check the visible record before editing or duplicating it. **Save** stores the catalog in the Rust profile. **Cancel** discards the session’s catalog changes. If the profile catalog cannot load, the manager preserves the file. Restore a readable catalog and choose **Retry**.

In **MAF scaling**, confirm the destination and operating mode. Pasted flows and catalog transfers use kg/hr. A g/s destination converts those values before preview. If the table does not declare a supported unit, choose the destination unit before previewing an external transfer. Use **Open MAF Mode Table** to inspect the switch when available. Choose the current editor table, pasted values or a saved transfer. Apply any local Source edits you want to keep before switching to MAF scaling. Applying a MAF result closes Studio. Set the source and target diameters. Changing the unit converts both diameters. Changing the transfer keeps diameters you typed and fills untouched fields from the catalog. Check the diameter and area ratios, percentage flow change, voltage breakpoints, pull-up, series resistance and output multiplier.

Compare **Transfer curve**, **256 × 1** and **16 × 16** at the same point. In the curve, Tab to the sample slider. Use the arrow keys to move one point or **Home** and **End** to reach the endpoints. Returning from Curve restores the previous grid zoom. Preview again after a catalog change. Check the table and file beside **Result** before applying, then inspect the result and save the ROM separately.

If scaled airflow exceeds the table maximum, the preview shows the first affected voltage, the peak request and the stored limit. Choose **Compare curves** to see the calculated curve, the stored curve and your reference. The shaded region marks limited points. The flattened part cannot represent any further increase in airflow. You can apply the limited table or revise the housing diameter, sensor, series resistance or mode and preview again. The flow multiplier must be zero or greater. With combined definitions, the editor looks for the mode switch in the table’s section first. A confirmed mismatch permits inspection only.

## Connect, replay and record

Open **Logger** with **Ctrl+L**. Logger starts disconnected. Choose a source in the top bar.

- **Connect…** opens the adapter settings. **COM serial** and **FTDI D2XX** are physical choices. **Scan** requests discovery for the selected adapter. Actual devices and timing still need qualification. For an offline connection, choose **Simulation**, supply the logger XML and replies JSON and choose **Connect**. **Cancel** stops a pending connection.
- **Open log…** loads a recorded CSV. Use one named time column, such as `Time (ms)` or `Time (s)`. It can follow an index column. Plain `Time` means milliseconds. Logger leaves invalid readings blank, keeps the other channels and reports the count and first affected row and channel. Check gaps before analyzing the recording. Duplicate channel IDs, invalid or decreasing timestamps and extra columns still prevent import.
- **More sources → Demo data** provides six simulated channels without a vehicle. **End demo** clears the readings and returns to source selection. Closing the Logger window also ends the demo.
- **More sources → Replay diagnostic session…** loads a DS2 logger definition XML and a scripted response JSON. Select both files together.

**Play** advances a demo, CSV or scripted replay at the selected speed. **Step** advances one sample. Choose **Close log** or **Close replay** to clear the session. To keep the last readings and restart later, choose the source label and **Stop replay**.

For a connected adapter, **Pause** and **Resume** control polling. **Disconnect** ends the session. **Reconnect** starts a new one. For DS2 sources, **Auto** can fall back to **Compatible** polling. Check unavailable channels after fallback.

Choose the source label to switch inputs or see polling options at narrow widths. **Channels** or **F11** shows or hides the channel list. The highlighted button and arrow indicate when the list is open. In a compact window, focus moves to the channel filter. **Esc** or **F11** returns focus to the control you came from.

Search by name, ID or unit. Star frequently used channels, filter to favorites or selected channels and choose the units. **Poll** requests acquisition. **Data**, **Review** and **Gauges** control visibility in Diagnostics, Review and Instruments. Open or save a profile to reuse the channel selection. Unavailable profile units leave the current unit in place. Editor overlays use the unit of the table or breakpoint. If no matching conversion exists, the Inspector reports the mismatch and the axis remains unmarked.

### Record to CSV

The bottom bar records new samples from the current source. **F1** starts or stops recording independently of playback. If you see **Waiting for playback**, use **Play** or **Step** to supply samples. For a paused adapter, use **Resume**.

The button reads **Start File Logging** for a physical adapter, **Record playback** for a CSV, **Record demo** for generated data, **Record replay** for a scripted session or **Record simulation** for a simulated adapter. Files from the last three sources include `demo`, `replay` or `simulation` in the filename.

1. Open **Options** on the recording bar using the gear button. Choose the folder beside **Directory** to change the destination from your home folder. Enter an optional log name and choose relative or absolute time.
2. Leave **Trigger** off for immediate recording, or select a channel ID, direction and threshold in the displayed units. Press **Esc** to return to the bar and choose the recording button or **Arm Logging**. A trigger channel is read even when unchecked and has a CSV column only when polled. Recording includes the first sample meeting the condition and excludes the first sample outside it.
3. Watch the state, elapsed time, filename and written rows beside **Stop Logging**. Hover for the path. Changing views or pausing the graph leaves recording running. Stop logging before changing polled channels, units or loading a profile.
4. Use **Stop Logging** or **Disconnect** to finish. Check the final row count and any write error. Select a session file and choose **Export…** for a persistent copy. Export temporary recordings, profiles, graphs and Dyno runs before exiting.

In the Logger, **F9** clears the channel selection when logging is stopped and no trigger is armed. **F12** cycles instrument styles.

### Diagnostics and Instruments

**Diagnostics** lists current readings and extrema. Waiting, missing, stale and unavailable readings are different from a measured zero. Choose the **Reset min/max** icon beside **Max** to start new diagnostic extrema. During DS2 acquisition or scripted replay, matching logger IDs can highlight table breakpoints. Pausing playback or disconnecting clears the overlay. CSV and synthetic playback leave the overlay off.

Choose **Cockpit** for a lead instrument, **Matrix** for a grid or **Compact** for more readings. Drag the handle on an instrument or focus it and use the arrow keys to reorder. Choose the instrument title to adjust its size, style or warning while watching the instrument. **Done** or **Esc** closes the settings. A waiting dial has no needle until a reading arrives. Use Tachometer, Needle, Digital, Horizontal, Vertical, Trend, Deviation, Dual or Switch. Dual uses a second displayed channel. Deviation shows the difference from the configured warning or the indicated baseline.

Right-click an instrument to set or clear a warning or reset that instrument’s extrema. Compatible unit changes convert thresholds. Styles, sizes, order and warnings persist by channel ID. Instrument extrema are independent of Diagnostics. Check the range label before interpreting a bar. An observed range follows the samples. A constant reading can stay at a nonzero value.

### Review a graph

A paused replay starts with no readings. Choose **Step** for one sample or **Play** for continuous replay. Missing readings break the line. Isolated readings appear as points.

Read each shaded heading with the plot directly below it. Match the color beside a channel to its line and to the reading at cursor A. When several channels share a plot, match the symbol in the heading to the same symbol on a visible sample. Symbols repeat after eight channels. Use **Split by channel** to separate overlapping lines.

Right-click a heading and choose **Plot options…** to change that plot. The plots share a time axis. A left arrow in a heading marks a reversed axis.

- **Grouped by unit** brings compatible channels together. For example, coolant and intake air temperatures can share one °C scale. Engine speed gets its own rpm scale.
- **Split by channel** puts each channel in its own plot.
- **Combined scale** puts every line on one numeric scale. A high rpm reading can flatten smaller signals.
- **Normalized 0–100%** compares trends by scaling each channel from its own minimum to its maximum. A constant channel stays at the midpoint. The heading still shows the original reading.
- **Compare CSV…** loads a second file and selects **Comparison overlay**. This view adds dashed traces for matching IDs and units. Check the horizontal scale for elapsed time or sample order when timestamps are tied. If individual plots run in opposite directions, follow the time labels on each plot. The first recording remains the analysis source.

#### Inspect and export a graph

- **Pause graph** freezes the traces and their warning lines while acquisition and recording continue. You can hide channels while paused. Choose **Resume graph** to pick up new channels or changed units. **Follow latest** returns to the incoming data. The recent graph retains up to 200 readings per trace. A sparse channel may extend farther back. A dash at the cursor means no retained value for that sample. Removing a trace clears its history.
- On an opened CSV, choose **Full recording** to reach earlier readings. Large files use a reduced overview. Enter inclusive **From row** and **To row** numbers and choose **Show range** to inspect a smaller section.
- Hold **Shift** and drag on the plot or use **A / B** and the two sliders. **Zoom interval** frames the selection. **Statistics** summarizes the underlying interval and shows the change between endpoints. With one cursor, analysis uses the loaded range.
- Drag to pan. Wheel or right-drag to zoom. Work over one axis to change only that direction. With the plot focused, arrows pan, + and − zoom, and **Home** restores automatic ranges. Right-click for **View All** and additional copy commands.
- **Plot options…** controls ranges, linked value scales, axis direction, points, grid lines, rectangle zoom, transforms and downsampling. Each representation remembers its options while you switch modes.
- To compare when two recordings reached the same range, open **Plot options…** in **Comparison overlay**. Turn off **Auto** on the Y axis and enter a minimum and maximum. On the X axis, enable **Auto** and **Visible data only**. Logger fits the time axis to readings in that range from both matching traces.
- **Export** lets you copy the graph as SVG or save it as SVG or PNG. **Save CSV** exports all loaded rows with original values and source timestamps in seconds, including the underlying rows for a file overview. Cursor readings use original values. **File time** shows the cursor’s original timestamp in milliseconds. The elapsed axis counts seconds from the recording origin.
- To save one pull, set **A / B** and choose **Export → Save interval as CSV** or right-click the graph. Check the row count above the command. The CSV includes both endpoints, intermediate samples and hidden recorded channels from the primary recording. To keep it after closing the editor, select it under **Temporary files** and choose **Export…**.

### Capture a Dyno or elapsed-time run

In Logger, open a recording for playback or use an existing connected session. In **Channels**, select **Poll** for the required IDs. Open **Dyno** and choose a mode.

- **Power & torque** needs engine speed (P8, rpm or r/min) and throttle (P13, %). These units also apply to loaded logs, Review intervals and recent samples. For older logs without unit labels, Dyno assumes rpm and percent. Check the vehicle and gear. Capture begins with the first pair at or above **Throttle min %**. The first complete pair below that threshold ends the pull.
- **Elapsed time** needs vehicle speed (P9). The calculation uses the source unit. Choose the fallback speed unit only when it is missing. Capture finishes after the measured distance exceeds 1,330 ft, just beyond the quarter-mile split.

Choose **Start capture** before the run. If replay is paused, choose **Play** or **Step**. Capture uses incoming samples across tab changes and can exceed the 200-row display history. **Stop capture** calculates the readings collected so far. **Cancel capture** discards this attempt. A disconnect or end of file also finishes capture. Check the completion reason and any incomplete-result warning.

After a capture, **Calculate** uses the captured readings even if you switched tabs during the run. Other analysis tabs keep their Review interval. To reuse an interval in Dyno, open **Review → Analyze selection… → Dyno + ET**.

File logging runs independently. Use the recording bar to keep a CSV. An in-memory capture ends at one hour of sample time or 8 MiB of input. To change the source, polled channels or their units, finish or cancel the capture first.

### Analyze a recording

In **Review**, set the interval and choose **Analyze selection…**. Check the inclusive rows, timestamps and channel units. Choose **Dyno + ET**, **AFR**, **MAF** or **Injector**. A file interval can include channels hidden from the graph. For a snapshot, pause acquisition while the desired samples are still in the recent 200. Reopen a saved CSV for an earlier interval. Switching tabs retains the analysis fields. A fixed CSV range stays available after stepping or choosing **Stop replay**. **Close log** clears the recording. Replacing the recording or changing the selected channel units requires a new review. Toggling visibility and resetting extrema keep the interval. CSV export covers the loaded rows, including those between overview points.

- **Dyno** also accepts a separate CSV or **Use recent samples**. For a separate CSV, Power checks RPM and throttle readings. Elapsed time checks speed. Both require valid timestamps and flag malformed readings in the channels they use. The folder button beside **Vehicle profile** opens a car XML file. Check the vehicle, gear, environment and RPM range for a single-gear pull. Choose smoothing order 1–19 and start at 9. A pull requires more samples than the order. Low orders can flatten peaks and high orders can distort them on short pulls. Inspect peak labels and the cursor. Use **Runs** to open or save a run. Under **Reference**, choose **Set as reference** for the displayed result or **Load reference…** for a saved run. Compare at common RPM. The temporary run remains available when you reopen Logger. Export it before closing the editor. Recalculate after changing an input. Check the source after recalculation errors because the previous successful result remains visible.
- **Elapsed time** uses vehicle speed and recorded timestamps. Check speed units and the start condition. Timings use recorded samples. A rolling start or an incomplete interval cannot establish a complete standing-start time. A speed column in m/s is converted to km/h. Choose mph or km/h only if the speed unit is missing.
- **AFR** pairs wideband and target measurements from each sample. Review coverage, the error distribution and the direction of measured minus target.
- **MAF** and **Injector** can analyze a fixed CSV selection while playback continues. Pause for recent samples or a live interval. Check channel IDs, units and **Sample filters**. Turn off individual optional filters only when you intend to admit samples without those checks. The review lists disabled filters. Both analyses still require closed-loop data. MAF requires voltage and distinct Learning and Correction channels. Injector requires pulse width and load. Review the fit, sample counts, rejection reasons and extrapolation.
- Open the intended destination table and choose **Review in editor**. For an unrecognized table name, choose its role for this review and select **Preview for this role**. Confirm the units and destination. Custom MAF scaling requires an ordered voltage axis, injector flow requires a single value in cc/min and latency requires a table in ms. The choice applies only to this review.
- Confirm the ROM, revision and table. Compare **Requested** with **Stored** for limited cells, including cells already at the limit. Extrapolation appears separately. Limited injector values require explicit acceptance. **Apply correction** writes the reviewed values to the open document. If the recording or document changes, review again.
- **Ctrl+Z** in the destination table undoes the correction. Applying it twice can compound scaling or add latency again. Each ROM keeps a reminder for each correction type. **Reset** starts a fresh analysis of that kind. Save and reopen the ROM to verify the changes on disk.

## Software updates

Open **Help → Software updates…** or use **Software updates…** in Settings. In builds with an update feed, automatic checks are on by default. The editor checks at startup when due and once a day while idle. Choose **Check for updates** to check now, including when scheduled checks are off. Editing works offline.

- Select **Update available** in the menu bar to read what changed. You can close the dialog and return later. **Download updates automatically** is off by default. Enabling downloads never authorizes installation.
- Choose **Download update**. The editor checks the signed release details and verifies the downloaded file. If interrupted, retry from this dialog.
- **Setup installations** — Export temporary work, stop recording, disarm triggers, finish captures, disconnect live adapters and pause playback. Open updates from Help. Choose **Install update…**, then **Close and install**. Save any remaining ROM edits or keep editing. Setup starts only after the editor and Logger close.
- **Portable copies** — Choose **Open download folder** and extract the verified ZIP into a fresh folder. Keep the previous folder and a backup of your settings.

Beta 1 users need one manual upgrade to a version with update support. Builds without a configured feed offer **View releases**.

## Command line

Run these PowerShell examples from the folder containing `suite.exe`. Substitute your own filenames, table name and logger channel IDs.

```powershell
.\suite.exe roms --def example.xml
.\suite.exe tables --def example.xml --bin copy.bin
.\suite.exe read "Table name" --def example.xml --bin copy.bin
.\suite.exe checksum --def example.xml --bin copy.bin
.\suite.exe checksum --def example.xml --bin copy.bin --correct --out corrected.bin
.\suite.exe logsim --logger-def logger.xml --script replies.json --channels E2,S8 --polls 4 --csv logs
```

Use `--xmlid ID` and `--frame BYTES` to disambiguate XML on image commands. Add `--reference full.bin` for an MS43 partial checksum. `--correct` updates the input BIN in place. Include `--out` to write to another path. Run `.\suite.exe --help` for accepted options.
