# Changelog

Versions use Semantic Versioning, with prerelease identifiers for alpha builds.

## Unreleased

- **Nitrogen and compressed air apart**, though both come through the nitrogen
  valve: the recipe says which one it cuts with, each has its own price under
  Gas costs, and a job is priced by its recipe. The checklist names the gas that
  must be connected. Recipes imported as AIR or N2 are told apart already;
  prices entered for nitrogen stay with nitrogen.
- **Large format**: a drawing longer than the table is divided into sections
  that are cut one after another, the sheet pushed on between them. Boundaries go
  where little is cut and can be dragged. Two crosses engraved in the waste, both
  exactly on one line across the table, give the sheet's place and angle for the
  next section: put the red light on each and hold a button. It stays one job,
  with one time, cost and entry in the cut history. Another job can be opened
  in between: the sheet cut in part is offered again with its parts or its
  saved job. Sheets longer than the table can be picked for it, and nesting onto
  one offers the edge margin the crosses need. Tested with the
  simulator only: try it on scrap first.
- **To and fro between the crosses** of a large job, also before they are taken.
  **Lower the head** lets it follow 3, 4 or 5 mm over the sheet for a fine red
  spot; between the crosses it goes up, across and down again by itself, to the
  same Z as before and without feeling for the sheet, which may be missing there.
- **A Z fault at a cross**, such as no sheet under the head, no longer stops the
  job: the head goes up by itself, a message says so, and a cross already taken
  stays taken. **Head up** also works from the lower limit.
- **Jogging while the head follows** the sheet is no longer refused with "the head
  is busy", and Go to origin, Go to X/Y and Start raise a following head first.
- **Sheet at an angle**: Run and the simulation show the parts turned with the
  sheet even when the job is refused or not compiled yet. They were drawn square
  beside the turned sheet.
- A tool panel left open in Setup closes when another job is opened.
- **Several cutting passes** cut only what is cut through. Engraved and marked
  layers of the same job used to be run as often as the cuts.
- **Pause in a contour cut in several passes** goes on in the round it stopped
  in. The place counted as several, one for each round, and Resume stayed locked.
- The simulator's **practice machine** makes a job with every bundled recipe.
  Values were missing in its machine file, so each of them was refused.
- OpenLaser **starts in Prepare**, with the job that was open or with nothing,
  ready to sketch. The open job stays, also over a restart, until it is cleared
  or another one is opened; small series are cut without saving anything.
- **Lead-in, lead-out, overcut and gap** show live under a magnifier while
  their values change. Contours with a gap or an overcut start differently than
  before: try them on scrap first.
- The **origin** is *Floating*, where the head stands, or *Absolute*, at a place
  on the bed that is typed or taken from the head. It can move after a
  finished cut.
- **Cancel** in the hint while the origin is picked takes the tap. It went
  through to the drawing and set the origin there.
- **CO₂** blows the gas its recipe names, through the same valves as fiber. It
  used to blow High Air whatever the recipe said; the bundled recipes name it.
  A new CO₂ recipe asks for its gas, and the layer dialog, the engraving panel
  and the recipe import show the machine's own names for the gases.
- **Every engraving runs at its own height.** One that followed another at a
  different height kept the height of the first. It is measured anew now. The
  lift after an engraving stops at the recipe's retract height over the sheet;
  it used to be added on top and could run into the upper limit switch.
- **A sheet lying at an angle** is no longer refused near its edges, and an
  origin set on it lies where the head stood.
- The **cutting calibration** speaks the chosen language throughout, also its
  layers, the job name and the note in the calibrated recipe. All columns of the
  **focus test** are cut beside the first: with a floating origin each used to
  start where the head was parked to set the focus. The head can be parked from
  the checklist in between. The proposal of the focus and the base test is a
  strip judged best, not a worse one at the edge, and every test is judged anew.
- A **calibrated recipe** cuts again after a pierce test. On machines whose files
  name the piercing time three times, the copy was refused as contradictory. In
  the test for thick plate, a recipe that glides down while piercing is compared
  with fixed heights, and the proposal lists its stages in plain words.
- **Drawings with thousands of holes** open in Prepare within seconds. They used
  to stop the page for minutes or not open at all.
- A drawing too large for the table says what it needs: dividing, a turn by 90°,
  or that it is longer than the table both ways and cannot be cut.
- **Costs, gas calibration and machine tests** use the machine's own names for
  the gases. Compressed air on another valve was shown, and priced, as nitrogen.
- A **new recipe** is listed at once and takes the gases of its laser.
- Long hints are shown in full, and messages of the machine's operations follow
  the chosen language.
- **Recipes of the same material and gas** can be told apart when choosing: a
  calibrated copy says so with its date, others by the value that differs.
- **Undo** and **Redo** pressed several times quickly on a heavy job count
  together. The presses made while it computed used to be refused.
- The **sheet tool** starts with the size of the table, and the sizes stay in
  place while choosing.
- A job too long for one program, about two hours, says so and what to do.
- The parts list counts only the contours still in the job, and the machine
  page names the real reason when a job cannot be prepared.
- **Adjust restart** is no longer offered after framing a finished job. Dates
  follow the chosen language.
- A job for the other laser asks to **switch the laser** instead of calibrating
  Z or calling itself ready.
- **Cutting passes** go back to one when the material, its thickness or the laser
  changes: three passes for thick acrylic stayed on for the steel after it. The
  length shown counts every pass.
- An **area with micro joints**, or left open at its seam, can be picked for
  engraving.
- **Bend relief** starts with the thickness of the job's material.
- A recipe copied to another thickness is **no longer marked as calibrated**, and
  renaming says that it covers every recipe of the material.
- **Bridges** can be deleted while placing them, with a button to stop placing,
  and the bar for picked places keeps its buttons readable.
- A ring skipped on the screen counts as not cut through, as one skipped with the
  pendant does.
- Messages say what to do, not only what is wrong, in German where the rest is.
- A **nested sheet** is drawn where it lies: it moves with the job origin until
  it has an origin of its own. It used to be drawn at the corner of the bed.
- A contour deleted in Prepare is gone from its sketch too.
- Libraries with published security advisories (tokio, serde_json, url, cookie,
  tao, rustix) or withdrawn versions (serde, pin-project-lite) are updated.
- Circles and arcs are drawn round in Prepare at any size, also zoomed in.
- The checklists and their editor show the default checks in the language of
  the rest, the gas check with its gas too.
- **Measuring the sheet** shows clearly what is chosen; rare values fold away.
- **Parametric sketcher**, optional: with the folder `solidcraft` that
  `sketcher/build.py` makes beside the configuration file or the program, Sketch draws with
  its engine inside OpenLaser: sketches hang on the origin, dimensions have names and
  formulas, patterns and offsets follow. The tool bar, its icons, the colours
  and the language are OpenLaser's, and only the flat sketch is reachable.
  Switching to Prepare hands the drawing to the job. Without the folder, and
  on phones, the built-in sketcher stays; the sketch menu switches between
  them. It is built from SolidCraft's open source, without its artwork, and
  is not part of the program file. Sketches of the built-in
  sketcher bring their dimensions along, and copies, patterns and offsets stay
  on the layer of what they came from. It does not load while the machine
  moves, as that would hold up the screen for a moment.
- **Pause in an engraving** halts in the next turn beside the picture. A turn
  that fell between two reports of the head's place used to be missed, and the
  pause could land in the marks some seconds later.
- A paused and resumed job stays grey on the sheet as a whole, not only from
  the last pause on.
- Setup has one quiet line above **Go to Run**: the material to choose, the
  recipe a layer still needs, what is wrong, or that all is set. A tap goes
  there.
- A sketch says when its part is larger or smaller in the open job.
- **Undo** and **Redo** are two large keys at the start of the tool bar in both
  sketchers, with their names in a wide window, instead of two faint icons
  among many. Bringing back a removed sketch is in the sketch menu, no longer a
  link that stays on the page.
- In a narrow window, such as half a screen, the steps at the top no longer run
  under the buttons beside them.
- A cut stopped or paused right beside a corner finds the place to go on from.
  Two steps of the path a hair's breadth apart counted as two places, and the
  restart point had to be chosen by hand.
- Enlarging a part no longer opens gaps where its lines meet (*is not
  continuous*): files keep a few decimals, and the job scaled what was missing.
- An imported part edited as a sketch keeps the leads, starts, micro-joints
  and other settings picked on contours that did not change, also where the
  edited drawing starts them elsewhere or runs them the other way.
- Only the open sketch and what the server does not have yet is kept in the
  browser, so its storage no longer fills up with sketches.
- **Repair drawing** puts a traced or carelessly exported drawing right in one
  go: outlines made of short jagged strokes become the lines and arcs they
  were meant to be, gaps close, lines drawn twice and the tiny loops of
  overshot corners go, and contours that cross themselves are taken apart. It
  is in both sketchers, in a part's menu and on the geometry error in Setup,
  and is offered after importing a drawing that needs it. Before and after
  show under a magnifier; one Undo takes it back in a sketch, and a part is
  overwritten or saved as a copy. It replaces **Simplify drawing** and
  **Repair contours**.
- Messages about the geometry of a drawing are in German where the rest is.
- A drawing imported again after its part was overwritten is listed again.
- **Nesting** lays parts straight and as close as the set spacing. Copies of
  one part lie in rows computed at once, turned or shifted where that saves
  sheet; mixed parts are searched along their true outlines. Leads and the
  circles of residue cleaning keep their room only where they lie. Curvy
  outlines and grouped letters nest too, and *Across grain* counts from the
  drawing, so nesting twice no longer turns the parts back.
- The **simulation** plays on the Machine page, in the very view a cut is
  watched in, with a colour of its own on the head, its player and the edge of
  the drawing. The player takes the place of Start, Pause and Stop, and the run
  time and the costs that of the machine's functions; once the machine moves,
  its controls are back. A tap on a cut jumps to it.
- **One button for one thing.** Prepare no longer has Simulation, Copy job, the
  dry run, the zoom buttons or the sheet's place on the bed, which are on the
  Machine page or on the wheel; the layers of the picture there are in one
  menu, Display. A recipe shows its values once, tool panels have one Close,
  and the tools are arranged from the settings.
- What a file cuts plainly lies on **one layer** when it is opened. Bend and
  engraving layers, by their names, stay apart and are marked rather than cut
  through; the file's own layers come back with Take apart.
- Saving a recipe says when the open job cuts with it from now on.
- The head is small at cutting height and grows as it lifts, in the simulation
  and while the machine runs, where the cut now grows with the head as well.
  Run times, and the costs with them, count the lifts and pauses between cuts.
- **Inside and outside**: within a part only the outermost outline is an outer
  contour, and all that lies in it is cut from the inside, however deep it
  lies. An outline whose edges lie on several layers is one contour, so the
  holes in it are holes. Letters in rings and slots in such parts had their
  leads, and with them the kerf, on the good side.
- Tapping a contour in Prepare shows **all about this contour** on the right:
  its size, whether it is an inner or an outer one, to change with one tap, and
  its own lead, kerf, micro-joints, cooling and start. It applies to the same
  contour of all identical parts, also through nesting, or to this one alone.
  A side chosen here goes before one set in the lead or kerf settings.
- What lies inside is always cut before what is around it. An order picked by
  hand is kept, with a warning where it cuts an outline too early.
- Leads keep to the waste: where an arc has no room in a corner, a straight
  lead leads in along the middle of the corner.
- Cutting **only a selection** leaves the origin where it is, so a contour cut
  again lands in its place on the sheet. It used to move to the origin.
- Undo, moving a part and any other change made while the server still
  calculates are no longer refused or lost, and the result of a nesting search
  stays valid.
- The desktop window of a simulated machine says so in its title.
- New sketch tool **Bend relief** (Modify group): click a straight bend
  line from edge to edge and it is cut into torsion slots for folding
  sheet by hand. Each slot ends in angled hooks; the diagonal webs left
  between the hooks twist instead of bending, so the faces turn about
  their inner edges and do not wedge. Set sheet thickness, edge margin,
  slot width, web width, hook length and angle, slot length, and truss
  (webs alternating / \ / \) or all one way. Web, hook and slot length
  follow the thickness unless typed. The narrowest web to any other cut
  is checked; when hooks come too near other cuts they are flattened
  until every web is as wide as asked. The bend line becomes
  construction geometry and is not cut.
- Prepare has a **Bend relief** button beside Nest parts: set sheet and
  webs there, then open a part of the job in the sketch with the bend
  tool ready. Values set there or in the sketch are shared and kept.
- Bend relief takes the **bend angle**. Every value follows sheet
  thickness and angle: slot 2 · t/8 · tan(angle/2) (room for the pivot
  to sit up to t/8 below the inner face), hook 3.5 · t · angle/90 (same
  twist per mm), hook angle so the hooks reach about 1.5 · t to the side,
  web t, straight slot 5 · t, margin 1.5 · t but at least 3 mm.

## 0.1.0-alpha.4.1 — 2026-09-25

Fixes for running jobs on the laser's small PC.

- The screen no longer falls behind while a job runs or after it stops.
  The controller's state was republished after every poll, well over a
  hundred times a second, even when nothing had changed. It is now
  published only when it changes (about once a second at rest), and each
  screen gets at most 20 updates a second while the head moves. Taps
  answer at once and the head follows the cut on screen again.
- The run page rebuilds its cut history only when the job's progress
  record changes, not on every update.
- Pierce points on the run page are drawn smaller.

## 0.1.0-alpha.4 — 2026-09-25

Windows and Mac test builds shared with testers.

### Build

- `scripts/build_release.py` (`just release-build`) builds the UI, both Mac
  slices and Windows with the builder's home folder, Cargo home and checkout
  rewritten by `--remap-path-prefix`, and fails if a home-folder path is left
  in a binary. `scripts/package_release.py` refuses such binaries.

### Plain language

- Alarms have plain names and a "how to fix" line; the vendor label and bits
  are under Details. Every row that homing the head clears shares one card
  and one Home head button.
- Run shows one status line instead of three copies of the same refusal; tap
  it for which controls are blocked, the alarms and the original technical
  text. Toasts reword developer text such as `ManuParam.FC…` and keep the
  original under Details.

### Small screens and touch

- Four type sizes (13, 15, 18 and 24 px), nothing smaller, and every control
  at least 44 px. The phone and desktop layouts switch live as the window
  resizes. Fit frames the sheet and its parts, and cut lines are brighter.
  A selection no longer has a drag handle to scale it; Scale and the typed
  sizes set exact sizes.

### Speed on the laser PC

- Zooming and panning move the picture already drawn and redraw it a few
  times a second and once they stop, instead of every frame. A dragged
  selection is drawn once on a layer of its own and slid; the rest of the
  drawing is left alone until the drop. Grabbing a shape uses the same
  search as a tap, so the invisible wide copy of every contour is gone, and
  a selected part has one glow instead of one per contour.
- An edit no longer sends the whole toolpath to the screen: the run page
  fetches it once. Coordinates are sent to the micrometre and library
  thumbnails at thumbnail detail. On a 26-part job an edit's reply went
  from 5 MB to 0.7 MB.
- A held finger no longer opens the web view's own menu (Back, Refresh,
  Print) over the controls. A numpad opened for one value closes when
  something else is tapped, and opens with at most four decimals.

### Run and jog

- One Run chip beside Cut / Dry run says the next step (connect, home XY,
  home Z, calibrate Z, set origin) or why Start waits. Cut, dry run, frame
  and the layer views float over the machine area.
- Start needs Z calibrated for the current material at the current W table
  position; a changed material, reconnection or moved table asks again.

- A 3×3 jog pad with diagonals. A tap moves one step (0.1, 1 or 10 mm); a
  press held past 0.4 s jogs continuously and stops on release. Go to X/Y
  takes typed job or machine coordinates and moves on a held Go.
- Laser and gas tests, manual outputs and the mode switch moved from Settings
  to Run → Machine tests.

- Pause and Stop send the vendor's manual stop, in its order (NCModule
  0x10057240): the FIFO stop alone while a program runs, never the rapid
  axis stop with it; the laser, gas and outputs off; then the head cancel,
  the rise to the safe height on fresh head feedback, and the fiber head's
  mode. A command the controller refuses is sent again up to three times,
  50 ms apart, as the vendor does, and a refusal no longer drops the
  connection: the rest of the stop still goes out and the operator is
  told. A refusal is named by register and reason instead of "bad reply:
  frame is 9 bytes".

### Setup and sheets

- Sheets on hand: full sheets per material, thickness and laser with counts,
  kept in library folders beside their jobs, with remnants alongside. A
  completed cut takes one off.
- A nest fills the sheets you choose, in your order: nothing is suggested or
  added unasked. When the parts do not all fit, it says how many did and asks
  for the next sheet (one more of the last, or another). The progress bar
  keeps moving while the search packs.
- The sheet chooser rotates a sheet, offers common sheet sizes laid along the
  bed and keeps saved sizes on the machine for every screen. Add text moved from the parts library to Setup
  and joins the open job.
- The drawing bar is one row: editing tools appear only with a selection, and
  Order drags the tools into your own sequence.

### Layers

- Layers as in LightBurn: ordered top to bottom by drag, each with a colour
  (from DXF layer and entity colours and SVG strokes), Output, Show, a
  recipe, and Cut or Mark. Marks never make holes or parts and carry no
  machining unless given their own; leads, joints, cooling, kerf and start
  can be set per layer. Cut layers run on the job's material; only a Mark
  layer among others asks for a recipe of its own.
- A tap selects the part whose line is nearest. Inside a shape each line's
  halo grows until it meets the next, so the middle of a hole takes the
  hole; outside every shape a halo reaches a fingertip. A second tap takes one shape of it, so inner shapes can be
  moved to another layer; then taps and a box take more shapes, of any part,
  such as all the letters of some text. The selection glows, so it shows on touch
  screens; one shape taken alone glows strongly and the rest of its part
  fades. A drag inside the selection's box moves it. Layer colours leave out
  the selection's orange.
- The machining bar and the drawing bar are one component, arranged with
  Order the same way; machining tools have icons. The machining bar shows
  every tool, along the top and on down the left of the drawing, with no
  All tools menu.
- Cut order numbers on the drawing follow the order the job cuts in, for
  every strategy, not only one picked by hand.
- Setup's side panel fits without scrolling: a one-row material with its
  values, then the layers under it, and gas and laser folded to one line.
- One place for layers: the list under the material drags to reorder and
  switches output; tapping a layer opens its sheet (colour, name, show,
  Cut or Mark, recipe, machining). **Layer** in the drawing bar only moves
  shapes, and a new layer opens its sheet. Layer colours follow their names,
  so reordering keeps them.

### Materials and recipes

- Import files, folders or a drop, with a review that assigns each file to a
  material, flags duplicates (same material, thickness and gas) with
  Replace, Keep both or Skip, and reads nozzle, focus and lens from the notes
  and file names. One material summary everywhere; Power is the peak power
  and Duty the duty cycle.
- Recipe fields use M-Laser's names (Cut Power, Peak Current, Cut Freq …),
  with a line explaining the common ones.

### Settings

- One sidebar (General, Machine, Materials & processes, Calibration, Network
  & phones, Advanced controller parameters) with search and real switches.
  Settings save as they change; Pending changes appears only for what writes
  the machine or unsaved jobs.

### Parts library

- One filter row with search and a Filter menu for laser type and favourites,
  one place to import, larger previews and correct counts ("1 path").

### Import

- DXF splines, ellipses and blocks (mirrored, nested and arrayed inserts)
  become arcs and lines; small gaps are joined and duplicates removed, with a
  report; hidden layers are left out and layers can be chosen. SVG sizes use
  real units and ask when the scale is ambiguous; circles and arcs stay true
  arcs. A review shows the size check and open or self-crossing shapes. 27
  authored CAD fixtures with curve-accuracy tests.
- Checked against about 3,200 public test drawings (ezdxf, ACadSharp,
  dxf-parser, LibreCAD, OpenSCAD, resvg); none crashes or hangs. One entity
  that cannot be cut no longer refuses the whole DXF: shapes with no length,
  3D entities, curves off the XY plane and text that cannot be laid out are
  left out and listed, and polylines drawn with width are cut on their
  centreline. DXF in centimetres, metres, feet, mils and other units, older
  DXFs in their Windows code page and binary DXF are read. MTEXT wraps to
  its box and drops formatting it cannot draw. Skipped entities are listed
  once per kind. SVG filters, and clips or masks around the whole artwork,
  are ignored with a note; a clip that hides artwork is still refused, as
  are SVGs with embedded images.
- Folder import skips the `._` files and `__MACOSX` folder a Mac puts in
  zips, which carry a drawing's extension but are not drawings; picked on
  their own they are named instead of failing to parse.

### Gas and laser costs

- Laser-on and gas-on time per gas from the compiled program and each run's
  actual figures; Settings → Gas costs (refill or bulk price, compressor air,
  flow from the nozzle or a fixed L/min, currency); a Gas & laser card with
  past runs and totals; a 60-second gas calibration. Imperial units show gas
  in cubic feet. Flow estimates are not yet checked against a machine.

## 0.1.0-alpha.3 — review candidate

Local review candidate built on 2026-09-22. Not published.

### Plate contact and pauses

- A pause, from the Pause button or from an alarm such as the nozzle touching
  the plate, now switches the laser off with the stop, raises the head to the
  machine's safe height (`ZFSafeHeight` at `ZFUpSpeed`), and only then switches
  the gas off. The head rises only when it is referenced, free of Z faults, not
  under an emergency stop, and below the safe height. The
  pause waits at most 3 s for the head, so a head controller that stays busy
  after a touch no longer holds the screens in "running" until the pause
  fails. Each step is written to `server.log`. Stop and
  a pause after lost feedback still switch everything off at once and leave the
  head where it is.
- While a program cuts or frames, the head's alarm word is read between the
  full feedback polls, so a touch pauses the program within a read or two
  instead of up to a poll later. A controller that answers slowly falls back to
  the ordinary poll.
- A head jogged down onto the plate stops and rises to the safe height, and a
  head touching the plate may be jogged up.

### Jobs of several parts

- Pick several parts on the Parts page (desktop and phone) and set them up as
  one job: they open side by side in the order picked, wrapping at the bed's
  width, each part its own shape for nesting.
- Setup lists the job's parts; **Add parts** adds more beside the layout as one
  undoable edit, and a part's shapes can be selected from the list. Removing
  every shape of a part takes it out of the job; Undo brings it back.
- A saved job keeps its parts in order. Jobs of one part are stored exactly as
  before; a job of several parts is job schema 2, which earlier builds decline
  to open. Retained working copies follow the same rule.
- A part used by a saved job cannot be deleted, and the refusal names the job.
  Saving nested sheets makes each sheet a job of only the parts on it.
- When a saved job's parts change on two screens, its parts and layout merge
  as one choice instead of value by value.

### Nesting

- The drawing shows a running search as it goes: each part as it is placed and
  each tighter arrangement, on the sheet the search last changed, with that
  sheet's own stock and cutouts. Only the checked result can be applied.
- Nesting several parts onto a remnant and overflowing onto fresh sheets is
  covered by an end-to-end test.

### Drawings

- **Simplify drawing** saves a part's drawing as a new part with runs of short
  lines joined into arcs and lines within 0.01 to 0.1 mm, repeated contours on
  the same layer and specks removed. The original part is unchanged.
- One sheet now prepares up to 20 000 contours (was 5 000) and 200 000 lines
  and arcs (was 100 000); heat spreading takes a full sheet and nearest-next
  ordering 10 000 contours. Preparation measured about 0.3 s at 20 000 contours.
  Limit messages name the limit and what to do.

### Fixes

- Nesting compacts from the first fit's own width, so a sheet is never
  looser than its first arrangement; identical parts pack into a tight block
  instead of spreading across the sheet.
- Side panels scroll when their content is taller than the screen; Setup
  keeps Save, Dry run and Go to Run in reach below its cards.
- Re-nesting one sheet of an unsaved set numbers the new sheets from it.

### Validation limits

Automated checks and simulator runs only, including multi-part jobs, live
nesting and nesting onto a remnant.

## 0.1.0-alpha.2 — review candidate

Local review candidate built on 2026-09-22. Not published.

### Touch controls

- Machine motion, framing, Start and Resume, the laser pulse, gas tests and the
  laser mode switch act only after a held press; setting an origin is held too.
  A tap only prompts "Press and hold". The hold times (1 s and 0.75 s by
  default) are shared by every screen and adjustable from 0.3 s to 3 s under
  Settings → Display.
- Stop and Pause stay one tap, and a Stop is in the desktop top bar on every
  page.
- Deleting parts, jobs and recipes, discarding drafts and edits, writing
  controller settings, applying matrix correction, turning a job's checklist
  off and disconnecting mid-job ask for confirmation.
- Disabled machine controls say why on screen; touch targets are at least
  44 px; errors stay until dismissed; dialogs close only on a completed tap.
  The rules are in `ui/DESIGN.md`.

### Fixes

- Run and Frame are refused while a job is paused; Frame previously discarded
  the paused job.
- Switching between fiber and CO₂ keeps the XY reference while the controller
  reports it and the axis configuration is unchanged.
- A bad head calibration is reported without dropping the controller link.
- Held jog and output controls keep working after many page reloads.
- DXF drawings without units warn that they were read in millimetres.
- Multi-sheet nesting compresses the last sheet with the remaining search
  time, and starts a new sheet before preparation's contour limits.
- An unreadable library file is left untouched and listed on the Parts page
  instead of preventing the library from opening.
- SVG files with a document type declaration import; entity declarations are
  refused.
- Quitting from the macOS Dock or at logout shuts down the machine service.
- Motion sampling keeps its cadence across segments shorter than one
  interpolation cycle.

### Validation limits

Automated checks and simulator runs only. The carried-over XY reference and
the sampling change are not yet verified on a physical controller.

## 0.1.0-alpha.1 — 2026-09-17

Initial public source alpha. Application binaries are not published.

### Operator workflow

- Pause retains the execution position, controller connection and visible cut
  history. Manual movement while paused preserves the return point for Resume.
- Stop ends the run and opens postflight, including when paused.
- Editable preflight, pause and postflight checklists, with direct Edit actions
  and gas testing that preserves completed steps for the same setup.
- Larger XYZ controls and a full-width Frame action.
- Opening a part starts without a previous job's stock or nesting attached;
  saved jobs and pending drafts retain their own setup.
- Sheet history, inspected remnants and multi-sheet nesting with recorded cut
  areas excluded from future layouts.

### Materials and settings

- Bundled clean MLaser metal recipes and default vector material artwork.
- Editable nozzle diameter/type and manual optical focus; original MLaser XML
  remains importable when those optional fields are absent.
- CO₂ uses High Air for cutting, piercing and gas checks.
- Larger recipe actions and revised material cards and header.
- Compact Settings navigation, a separate Matrix correction tab and Import
  backup.xml alongside Read controller / Write controller.

### Desktop and documentation

- Windows x86_64 and universal Intel / Apple Silicon macOS packaging.
- The UI, assets and notices are embedded in the application.
- Closing the native window shuts down its Rust service.
- Controller command completion publishes its resulting state before replying,
  avoiding a native-app startup race that could report connected without binding
  the machine settings.
- Local-network hosting at `http://openlaser.local` on port 80 by default.
- Version shown in Settings and available with `--version`.
- Setup/operator manual and reproducible packaging instructions.

### Validation limits

Automated checks and simulator runs verify software behavior. They do not certify
machine compatibility, cut quality or physical safety. Real-machine pause/resume
retesting and Windows runtime acceptance remain release-review tasks unless a
separate acceptance record says otherwise. The macOS alpha is ad-hoc signed and
not notarized; the Windows alpha is not publisher-signed.
