<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="ui/static/logo-white.svg">
    <source media="(prefers-color-scheme: light)" srcset="ui/static/logo.svg">
    <img src="ui/static/logo.svg" alt="OpenLaser" width="350" height="100">
  </picture>
</p>

<p align="center"><strong>Laser control, from drawing to cut.</strong></p>

<p align="center">
  <a href="https://github.com/jake30m60-art/Open-Laser/blob/main/assets/readme/openlaser-video.mp4">
    <img src="assets/readme/video-poster.jpg" alt="Watch the OpenLaser product video" width="720">
  </a>
  <br>
  <sub>▶ Watch the product video (2:45 minutes, with sound) ·
  <a href="https://www.youtube.com/watch?v=mE4t7rmcuec">Original project overview on YouTube</a></sub>
</p>

Open-source control software for fiber and CO₂ laser cutters using the MCC100
motion controller, including the Au3tech NexCut X1 card in Gweike M-series
machines supplied with M-Laser.

OpenLaser brings drawing import, cut preparation, material recipes and machine
control into one application. A Rust server runs on the machine PC and serves
a touch interface on the desktop and phones on the local network. Your parts,
jobs and settings stay on that PC.

**0.1.0-alpha.4.1 — alpha.** A ready-to-run Windows program is attached to the
[releases](https://github.com/jake30m60-art/Open-Laser/releases); macOS and Linux
are built from source. Automated checks cover offline
preparation, compilation and a loopback controller simulator. Physical
compatibility and commissioning across machine variants remain unverified. Keep
the machine's emergency stop accessible and supervise operation.

**[Setup and operator manual](USAGE.md)** · [Changes](CHANGELOG.md) ·
[Build and release instructions](RELEASING.md)

![OpenLaser desktop setup showing a flange, the machining tools and the lead-in under the magnifier](assets/readme/desktop-setup.jpg)

*Desktop setup with a sample part in the simulator.*

## See it in action

**Draw it right here.** Type a size, and patterns follow.
([Parametric sketcher](#parametric-sketcher), a package of its own.)

![Parametric sketcher with a flange and a circular pattern of eight holes](assets/readme/sketcher.jpg)

**Messy drawing? One button.** Repair turns jagged strokes into clean lines and
arcs, and shows before and after under a magnifier.

![Repair dialog turning 1120 strokes of a traced gear into 63 lines and arcs](assets/readme/repair.jpg)

**Fill the sheet.** Parts are nested by their true outline.

![Nesting result with 27 parts on one 1000 by 500 mm sheet](assets/readme/nesting.jpg)

**See it before you cut it.** The simulation shows run time, gas use and cost
per part.

![Simulation of the nested sheet with run time and a cost breakdown](assets/readme/simulation.jpg)

**Longer than the table?** Large format divides the job into sections. Drag the
boundaries where you want them; two engraved crosses line up the next section.

![A 2200 mm panel divided into three sections with draggable boundaries](assets/readme/large-format.jpg)

**Sheet lying crooked? No problem.** The head finds the edges, and the whole job
turns with the sheet.

![A measured sheet lying at an angle, with the part turned to match](assets/readme/measure-sheet.jpg)

**Keep the leftover sheet.** Save what is left after a cut, and nest the next
parts around the old cut-outs.

![Twenty flanges nested on a remnant around its earlier cut-out](assets/readme/remnant.jpg)

**Calibrate your own cut.** Cut one coupon, judge the rings, and get the duty
curve as a calibrated recipe.

![Calibration assistant with five ring sets coloured by their rating](assets/readme/calibration.jpg)

**Engrave photos.** Import a picture, set its width, and it becomes engraving
lines.

![A mountain lake picture as engraving lines on the canvas](assets/readme/photo-engraving.jpg)

*Recorded with the built-in simulator. Parts and prices are examples.*

## What it does

- **Parts and jobs:** import DXF and SVG drawings, turn text into outlines, and
  keep reusable parts, saved jobs and material recipes in a local library.
- **Cut preparation:** kerf compensation, leads, micro-joints, bridges, cooling
  and cut order, with a preview before running.
- **Nesting:** arrange quantities across numbered sheets with spacing, grain,
  stock outlines and saved remnants, using Sparrow.
- **Large format:** cut a drawing longer than the table in sections, the sheet
  pushed on between them and found again by two engraved crosses.
- **Machine control:** connect, home, jog, frame, Start, Pause, Resume and Stop,
  with alarms, preflight/pause/postflight checklists, and restart controls.
- **Machine setup:** import vendor XML backups, edit machine settings and
  material recipes, and apply nine-point matrix correction.
- **Desktop and phone:** the same Parts → Setup → Run → Settings workflow,
  shared workspace and machine session, with metric or imperial display units.
- **Built-in simulator:** develop and explore the workflow without a controller.

STEP import, fill and scan engraving, fly cutting, camera integration and
automatic updates are outside the current scope.

## Try it without a machine

Install Rust **1.97+**, Node.js **22.12+**, and
[just](https://github.com/casey/just), then run from the repository root:

```sh
just ui-install
just ui-build
cargo run -p openlaser -- --simulate --no-browser --data ./data/simulator
```

Open [127.0.0.1:8080](http://127.0.0.1:8080). The simulator uses its own data
directory in this example. Connect and home the simulated machine through the
interface before exercising machine controls. For a fresh source checkout,
first import `fixtures/xml/harness-backup.xml` under Settings → Machine settings
as the synthetic simulator configuration. Never use that fixture for a real
machine.

## Build from source

```sh
just ui-install
just standalone
```

The release executable is `target/release/openlaser` on macOS and Linux, or
`target/release/openlaser.exe` on Windows. It embeds the UI, fonts, material
artwork and license notices.

On Windows, `just standalone` downloads Microsoft's WebView2 bootstrapper and
verifies its pinned SHA-256 hash before embedding it. The installer remains a
local build input and is excluded from Git. Cross-compilation and packaging
instructions are in [RELEASING.md](RELEASING.md).

### Parametric sketcher

The built-in sketcher needs nothing else. The parametric one, with formulas,
patterns that follow and the full set of constraints, is a package of its own in
the releases: put its folder `solidcraft` beside the program. It is built from
[SolidCraft](https://github.com/tangency-labs/solidcraft)'s source, with
Rust 1.99.1, its `wasm32-unknown-unknown` target and wasm-bindgen 0.2.129:

```sh
git clone https://github.com/tangency-labs/solidcraft
git -C solidcraft checkout 4b3c6ab96a3ce5c2e8172c0eb86f038721dabab2
python sketcher/build.py solidcraft
```

This takes about an hour and 8 GB of memory. Put the result, `target/sketcher`,
beside the program or its `machine.toml` as a folder named `solidcraft`. The
script changes the source folder it is given, so use a clone of its own.

The bundled material library includes 50 metal recipes from the supplied clean
Mlaser library, plus the existing basswood recipe. Metal recipes use OpenLaser's
default artwork and offer editable nozzle diameter, nozzle type and manual focus.

The native window uses WebKit on macOS, WebView2 on Windows, and WebKitGTK on
Linux. Linux builds require GTK 3 and WebKitGTK 4.1 development packages
(`libwebkit2gtk-4.1-dev` on Debian/Ubuntu). Use an MSVC Rust target for a
single-file Windows build; a missing WebView2 runtime requires a one-time
online setup. See the [application guide](USAGE.md#install-and-launch)
for installation and [RELEASING.md](RELEASING.md) for cross-compilation and
versioned packaging.

The application starts disconnected. Closing its native window stops the
machine session and waits for the Rust service to exit. Use `--no-browser`
for a server that runs independently, and `openlaser --shutdown` to stop it,
with the same `--data` or `--config` arguments if supplied at launch.

## Use a phone on the shop network

The desktop app shares on the shop network by default. For a headless server,
launch with `--lan`, or enable `lan = true` in `machine.toml`, then open
[openlaser.local](http://openlaser.local) on the same network. `/mobile` opens
the phone layout explicitly; `/app` opens the full desktop layout.

LAN sharing uses HTTP port 80 by default and assumes a trusted local network:
there are no accounts or pairing codes. One screen controls the workspace at
a time, and every screen can stop motion. The host must allow the HTTP port
and multicast DNS; discovery status appears in the Local network panel.

<p align="center">
  <img src="assets/readme/phone-setup.png" alt="OpenLaser phone setup with drawing preview, material selection and compile controls" width="312">
  <img src="assets/readme/phone-run.png" alt="OpenLaser phone run page with progress, Start and Stop motion" width="312">
</p>

*Setup and Run in the phone interface.*

For the complete workflow, placement, sheet history, remnants, restart, machine
settings, data storage and network configuration, see the
[setup and operator manual](USAGE.md).

## Development

The backend is a Rust workspace; the UI uses Svelte and TypeScript. Protocol
encoding and compilation are separate from the controller session, disk
storage and HTTP server.

| Area | Crates / directory |
| --- | --- |
| Geometry and preparation | `openlaser-core`, `openlaser-prep`, `openlaser-correction`, `openlaser-nest` |
| Import | `openlaser-dxf`, `openlaser-svg`, `openlaser-xml` |
| Controller format and compilation | `openlaser-protocol`, `openlaser-compiler` |
| Machine session and simulator | `openlaser-controller` |
| Storage and networking | `openlaser-library`, `openlaser-network` |
| API and executable | `openlaser-server`, `openlaser` |
| Desktop and phone interface | `ui/` |

Run the same checks as CI:

```sh
cargo install cargo-deny
just check
```

For UI development, run the simulator command above in one terminal and
`just ui-dev` in another. Contributions should include relevant regression tests and keep touch controls
usable. Read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow.

## License

[GNU GPL v3.0 or later](LICENSE). Bundled third-party assets retain their own
license notices.
