# Mockup-UI

* ✅ ViewCube not reflecting the model orientation. Top of model vs Bottom of viewcube.
* ✅ Bottom panel is removed; Design History is dropped (D-47).
* ✅ A borderless panel at window bottom will consist of a Navigation Bar (for moving and zooming the camera) and Display Settings (for changing how the model and workspace look). Navigation Bar icons will be SVG at 24px square; the bar container will be centered at bottom. 

* ✅ Top Toolbar ribbon has icons now. Ribbon icons are at `ScrapBook/cam-ribbon-icons-48px`. Content of the folder can be copied to `ui-mockup/`
* ✅ Enhance ViewCube by adding click zones for rotations. Click zones highlight on mouseover, rotate cube and view. ISO must be a button toggle between "ISO" | "PER".
* ✅ "View" (top-right) button can be removed.
* ✅ "Setup, Contour, Pocket, Drill, Post, Library" get the 48px icons. div.group-box must be removed.
* ✅ Setups are visually separated into "Setup", "2D", "3D", "Drill", "Actions", "Manage" sections, and labelled with text.
    * Each section gets an appropriate 48px SVG operation icon. Generate an placeholder icon for missing icons.
* ✅ Toolpath tracking visualization needs to advance by elapsed time smoothly rather than jumping to end of gcode-blocks. Need nice animation.
* ✅ Toolpath tracking player progressbar needs a fixed width. 
* ✅ Add single-arrow back & forward buttons to forward/reverse tool (cursor) to gcode-block ends. Double-arrow buttons forward/reverse to end of the operation.
* ✅ Each BrowserTree item is a BrowerItem.vue. Each BrowserItem is expandable to reveal the assigned tool; visibility of the respective tool path is switchable (eye icon); has 16px-sized icons for the operations status (toolpath is valid, warning, error); has a 16px sized icon identifying its operation; has their own menu: ("Edit..."", "Delete", "Duplicate", "Rename", "Show/Hide" <more>).

* ✅ Oversight on my part: The BrowserTree root is a Setup, a container of the BrowserItems operations. The stock, the machine, origin, ?tbd.
