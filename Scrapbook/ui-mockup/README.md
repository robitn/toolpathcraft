# ToolpathCraft UI mockup

A standalone, clickable mockup of the UI design (Spec Section 8, D-33 to D-43, with D-47 removing Design History).
It is not the app. It has no CAM, no file I/O, and no Tauri. The real app is in `../../tpc/`, which this does not touch.

## Run

```sh
cd Scrapbook/ui-mockup
npm install
npm run dev        # http://localhost:5180
```

## What you can try

* **Browser tree (left).** The root is the Setup. It holds Stock, Machine (opens the manager), Origin, greyed Work holding (fixture library) and Stock offset (stock to part) rows (more setup items are still to come), and the Operations container. Tool Library is a footer link outside the setup. Sequence / By tool toggle. Each operation is a `BrowserItem`: expand it to see its tool, switch its toolpath on or off with the eye, read its 16 px operation and status icons (valid, warning, error), or open its menu (Edit, Rename, Duplicate, Show/Hide, Move up/down, Delete). Drag to reorder in Sequence (one undo step). Double-click to open the card.
* **Operation card (floating).** Drag the header to move it. Tabs, staged edits, OK / Cancel. While it is open, the tree locks and Undo/Redo are off. Orbit, pan, zoom and the View Cube still work.
* **Ribbon.** One row of labelled sections (Setup, 2D, 3D, Drill, Actions, Manage) with 48 px icons from `src/ribbon-icons/` (copied from `Scrapbook/cam-ribbon-icons-48px`; files 12 to 18 are placeholders). Greyed buttons are for later stages. Simulate plays the toolpath cursor.
* **Tool Library Manager and Machine Profile Manager.** Library > Tool library / Machine profile. Save commits. Library edits are not undoable, as in Entry 15.
* **Viewport bar (bottom centre, borderless).** Navigation: Orbit, Pan and Zoom set what the left mouse button does, and Fit re-centres the view. Display settings: Grid, Axes, Stock outline, Part and Toolpath toggles. Icons are 24 px SVGs in `src/icons/`.
* **View Cube.** Inspired by CAD navigation cubes, with its own design. A small 3D widget draws a chamfered cube that turns with the camera: 6 faces, 12 edge facets and 8 corner facets (26 views), each highlighted on hover and clicked to rotate the view smoothly. It has face labels and an axis triad. Drag the cube to orbit the view; the viewport follows live (a drag of 3 px or less is a click). Around it: step arrows (15° orbit), curved arrows (90° turn about the vertical axis), and Home (isometric view). ISO | PER below it switches orthographic and perspective projection.
* **Toolpath.** Every visible operation is drawn, and the selected one is bright. The cursor moves by elapsed time (speed is a multiple of real time) and glides along each G-code block. « and » go to the start or end of the operation; ‹ and › go to the previous or next block end.

Undo/Redo: Ctrl/Cmd+Z and Ctrl/Cmd+Shift+Z. Esc cancels the card.

## Storage

Tools, machine profiles, user defaults and UI layout (card position, view toggle) are kept in `localStorage`. The Reset mockup button clears them. Operations are not persisted.

## Mockup simplifications (not decisions)

* Geometry is invented: a 60 x 44 mm block, and a 52 x 36 mm part outline. Toolpaths are simple zigzag, contour and drill patterns, not the planner's output.
* "Set as default" and "Restore factory default" act at once, as the spec says, with no confirmation.
* Post writes nothing. It is a mock success message (D-47).
