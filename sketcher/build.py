"""Builds the parametric sketcher that OpenLaser shows in its own page.

It is built from the open source of SolidCraft (MIT OR Apache-2.0), at one
commit, with OpenLaser's own symbols (icons.py) in place of the project's
artwork, no logo, and without its solid modeller and its usage statistics:

    python sketcher/build.py <folder of the source> [--out <folder>]

Needs Rust 1.99.1 with wasm32-unknown-unknown, and wasm-bindgen 0.2.129
(on the path, or named by WASM_BINDGEN).
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import icons

ROOT = Path(__file__).resolve().parent
COMMIT = "4b3c6ab96a3ce5c2e8172c0eb86f038721dabab2"
RUST = "+1.99.1"
TARGET = "wasm32-unknown-unknown"


def replace(file: Path, old: str, new: str) -> None:
    text = file.read_text(encoding="utf-8")
    if text.count(old) != 1:
        sys.exit(f"{file}: expected once, found {text.count(old)} times: {old[:80]}")
    file.write_text(text.replace(old, new), encoding="utf-8", newline="\n")


# What it says while a tool runs, where it has no German of its own.
GERMAN = {
    "click profiles in the view": "Elemente in der Zeichnung anklicken",
    "Midpoint line: click the middle, then an end": "Linie: die Mitte anklicken, dann ein Ende",
    "Tangent arc: click the end of a line or arc, then the arc's end": "Bogen: das Ende einer Linie oder eines Bogens anklicken, dann das neue Ende",
    "Ellipse: click the centre, the end of the major axis, then a point on it": "Ellipse: Mittelpunkt anklicken, dann das Ende der langen Achse, dann einen Punkt auf der Ellipse",
    "Slot: click the centre, an arc centre, then the width": "Langloch: Mitte anklicken, dann einen Bogenmittelpunkt, dann die Breite festlegen",
    "Arc slot: click start, a point on the arc, the end, then the width": "Gebogenes Langloch: Anfang, einen Punkt auf dem Bogen und das Ende anklicken, dann die Breite festlegen",
    "Arc slot: click the centre, the start, the end, then the width": "Gebogenes Langloch: Mittelpunkt, Anfang und Ende anklicken, dann die Breite festlegen",
    "Spline: click fit points; click the start to close smoothly, or right-click to finish; then select the spline to drag its tangent handles":
        "Kurve: Punkte anklicken; Klick auf den Anfang schließt sie, Rechtsklick beendet sie",
    "Control point spline: click control points; right-click to finish": "Kurve: Ziehpunkte anklicken, Rechtsklick beendet sie",
    "2-tangent circle: click two curves, then enter the radius (the circle goes between the two clicks)": "Kreis: zwei Linien anklicken, dann den Radius eingeben",
    "3-tangent circle: click three curves": "Kreis: drei Linien anklicken",
    "Counts include the original. Center balances copies; Flip chooses the extra side for even totals.":
        "Die Anzahl zählt das Original mit. Mittig verteilt die Kopien auf beide Seiten.",
    "Centerline: click lines": "Mittellinie: Linien anklicken",
    "click an axis or sketch line": "Eine Linie als Achse anklicken",
    "click sketch lines": "Linien anklicken",
    "click sketch points": "Einen Punkt anklicken",
    "Center point": "Mittelpunkt",
}

# Titles too long for the tool's window.
TITLES = {
    "cmd.sketch_move": "Verschieben/Kopieren",
    "cmd.sketch_delete": "Löschen",
}


def embed(source: Path) -> None:
    """In OpenLaser's page: its tool bar is ours, nothing turns the view, and
    the window of sketch options shows the running tool's own choices."""
    ui = source / "crates/ui-egui/src"
    replace(ui / "toolbar.rs", """    if crate::render_workspace::active(app) {
        crate::ui_kit::StageBar::cards(available, app.ui.layout)
    } else {""", """    if app.embed_editor {
        // Changed for OpenLaser: its page has the tool bar.
        let mut cards = crate::ui_kit::Cards::new(available, app.ui.layout, 0.0, WORKSPACE_WIDTH);
        cards.workspace = Rect::NOTHING;
        cards.ribbon = Rect::NOTHING;
        cards.bottom = available.top();
        cards
    } else if crate::render_workspace::active(app) {
        crate::ui_kit::StageBar::cards(available, app.ui.layout)
    } else {""")
    replace(ui / "toolbar.rs", """    crate::workspace::sync_context(app);
    let layout = app.ui.layout;
    let floating = Container::for_layout(layout, Surface::Panel).floating();
    let use_card_bounds""", """    crate::workspace::sync_context(app);
    if app.embed_editor {
        return;
    }
    let layout = app.ui.layout;
    let floating = Container::for_layout(layout, Surface::Panel).floating();
    let use_card_bounds""")
    replace(ui / "viewport.rs", """fn compass_enabled(app: &SolveApp) -> bool {
""", """fn compass_enabled(app: &SolveApp) -> bool {
    // Changed for OpenLaser: a laser looks straight down.
    if app.embed_editor {
        return false;
    }
""")
    replace(ui / "shell.rs", """    let content = content_rect(app, viewport);
    if side == crate::frame::Side::Right {""", """    let content = content_rect(app, viewport);
    if app.embed_editor {
        // Changed for OpenLaser: nothing stands above a tool's window.
        return content.top();
    }
    if side == crate::frame::Side::Right {""")
    replace(ui / "tools.rs", "_ => crate::sketch_tools::hint(id).unwrap_or_else(",
            "_ => crate::sketch_tools::hint(id).map(|text| solidcraft_ui_text::locale().label(&text).to_owned()).unwrap_or_else(")
    replace(ui / "sketch_modify_ui.rs", """    Field::hint("pattern_hint", "Counts include the original. Center balances copies; Flip chooses the extra side for even totals.")""",
            """    let text = "Counts include the original. Center balances copies; Flip chooses the extra side for even totals.";
    Field::hint("pattern_hint", solidcraft_ui_text::locale().label(text))""")
    # The middle a tool turns about, apart from the pattern's "Center".
    modify = ui / "sketch_modify_ui.rs"
    text = modify.read_text(encoding="utf-8")
    old = 'SelInput::new("Center", SKETCH_POINTS, false)'
    if text.count(old) != 3:
        sys.exit(f"{modify}: expected three times, found {text.count(old)} times: {old}")
    modify.write_text(text.replace(old, 'SelInput::new("Center point", SKETCH_POINTS, false)'), encoding="utf-8", newline="\n")
    # A sheet has no third axis to move in.
    replace(ui / "sketch_move_ui.rs", """    let mut spatial = enabled(extra);
    render(host, [Field::toggle("spatial", tr!("ui.sketch_move_3d"), &mut spatial).target("move:3d_toggle")]);""",
            """    let spatial = false;""")
    # A fault of this build is not one to report to SolidCraft.
    replace(ui / "dialogs.rs", """                fields.push(Field::action("issue", "Create Issue…", true, &mut report).target("dialog:create_issue"));""",
            """                if !app.embed_editor {
                    fields.push(Field::action("issue", "Create Issue…", true, &mut report).target("dialog:create_issue"));
                }""")
    palette = ui / "sketch_palette.rs"
    replace(palette, """/// The degree Control Point Spline starts at""", """/// Changed for OpenLaser: whether the running tool has choices to show.
pub(crate) fn tool_choices_shown(app: &SolveApp) -> bool {
    active_feature(app).is_some()
        || app.tool.as_ref().is_some_and(|t| takes_drawing_line_type(t.cmd) || crate::dim_view::supports_orientation(app, t))
}

/// The degree Control Point Spline starts at""")
    replace(ui / "panel_runtime/production.rs", """                !render
                    && (crate::sketch_palette::editing(app)
""", """                !render
                    && (!app.embed_editor || crate::sketch_palette::tool_choices_shown(app))
                    && (crate::sketch_palette::editing(app)
""")
    replace(palette, """    let active = app.session.active_sketch?;
    let world = crate::open_meshing::session_world(&app.session);
    let sketch = world.sketch(active)?;
    let solved""", """    if app.embed_editor {
        let spec = solidcraft_engine::find_command(app.tool.as_ref()?.cmd)?;
        return Some(crate::panel_runtime::PanelPresentation {
            title: app.tr_command(spec.id, spec.label).to_owned(),
            icon: spec.icon.into(),
            status: None,
            attention: false,
            actions: Vec::new(),
            menu_heading: None,
        });
    }
    let active = app.session.active_sketch?;
    let world = crate::open_meshing::session_world(&app.session);
    let sketch = world.sketch(active)?;
    let solved""")
    # Only the tool's choices and its line type: what is shown, and the way
    # out of the sketch, are on the page.
    replace(palette, """        let report_style = if is_fully_constrained {""", """        if !plain {
        let report_style = if is_fully_constrained {""")
    replace(palette, """        if let Some((family, current)) = feature {
            let section""", """        }
        if let Some((family, current)) = feature {
            let section""")
    replace(palette, "                if family.commands.iter().any(|id| crate::keymap::display_for(app, id).is_some()) {",
            "                if !plain && family.commands.iter().any(|id| crate::keymap::display_for(app, id).is_some()) {")
    replace(palette, """        for key in ["show_constraints", "show_dimensions", "show_points", "snap"] {
            if let""", """        for key in ["show_constraints", "show_dimensions", "show_points", "snap"].into_iter().filter(|_| !plain) {
            if let""")
    replace(palette, """        construction =
            crate::ui_kit::checkbox_row(""", """        construction = !plain
            && crate::ui_kit::checkbox_row(""")
    replace(palette, """        crate::ui_kit::section(ui, "more", more, false, |ui| {""", """        if !plain {
        crate::ui_kit::section(ui, "more", more, false, |ui| {""")
    replace(palette, """        section_alias("sketch_palette:options_fold", more);""", """        section_alias("sketch_palette:options_fold", more);
        }""")
    replace(palette, """    let draw_body = |ui: &mut egui::Ui| {""", """    let plain = app.embed_editor;
    let draw_body = |ui: &mut egui::Ui| {""")
    replace(palette, """        let footer_height = if at_top {""", """        let footer_height = if plain {
            0.0
        } else if at_top {""")
    for language in ("en", "de"):
        file = source / f"assets/locales/{language}.json"
        texts = json.loads(file.read_text(encoding="utf-8"))
        texts.update({key: value if language == "de" else key for key, value in GERMAN.items()})
        if language == "de":
            texts.update(TITLES)
        file.write_text(json.dumps(texts, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def prepare(source: Path) -> None:
    """The source as published, then OpenLaser's changes to it."""
    git = ["git", "-C", str(source)]
    head = subprocess.run([*git, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
    if head != COMMIT:
        sys.exit(f"the source is at {head}, not at {COMMIT}")
    subprocess.run([*git, "checkout", "-q", "--", "crates", "assets/locales"], check=True)
    ours, plain = icons.write_set(source / "crates/look/icons/design/svg")
    print(f"symbols: {ours} of our own, {plain} plain marks for tools that are not offered")
    # What a tool takes away is red, not orange.
    palette = source / "crates/color/inputs/palette.toml"
    replace(palette, 'source = "#c06f00"\nlight = "#c06f00"\ndark = "#b86f04"', 'source = "#c06f00"\nlight = "#c9382f"\ndark = "#e0645a"')
    # No project mark is drawn anywhere.
    glyphs = source / "crates/look/src/glyphs.rs"
    text = glyphs.read_text(encoding="utf-8")
    start = text.index("fn brand_mark_styled(")
    end = text.index("\n}\n", start) + 3
    text = (text[:start] + "/// Changed for OpenLaser: the project's mark is not drawn.\n"
            "fn brand_mark_styled(_p: &egui::Painter, _c: Pos2, _height: f32, _colours: [Color32; 3], _edges: bool) {}\n" + text[end:])
    glyphs.write_text(text, encoding="utf-8", newline="\n")
    embed(source)
    # No script runtime: it would need a C compiler, and a sketch runs no scripts.
    for file in ("Cargo.toml", "src/ts/mod.rs"):
        script = source / "crates/script" / file
        text = script.read_text(encoding="utf-8")
        text, found = re.subn(r'target_os = "freebsd"\)', 'target_os = "freebsd", target_arch = "wasm32")', text)
        if not found:
            sys.exit(f"{script}: the script runtime's list of targets is not where it was")
        script.write_text(text, encoding="utf-8", newline="\n")


# Small everywhere but where it works for every frame or every solve.
FAST = ("solidcraft-sketch", "solidcraft-math", "solidcraft-geom", "cad-geom", "epaint", "egui", "tiny-skia")


def build(source: Path, jobs: int) -> Path:
    home = Path.home()
    cargo = Path(os.environ.get("CARGO_HOME", home / ".cargo"))
    hidden = [(home, "home"), (cargo, "cargo"), (source, "source")]
    env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(f"--remap-path-prefix={path}=/{name}" for path, name in hidden)}
    sizes = ['profile.web-release.opt-level="z"', *(f"profile.web-release.package.{name}.opt-level=3" for name in FAST)]
    subprocess.run(["cargo", RUST, *(part for each in sizes for part in ("--config", each)), "build", "--locked", "-p", "solidcraft-web", "--bin", "solidcraft-web", "--target", TARGET,
                    "--no-default-features", "--profile", "web-release", "-j", str(jobs)], cwd=source, env=env, check=True)
    return source / "target" / TARGET / "web-release" / "solidcraft-web.wasm"


def package(source: Path, wasm: Path, out: Path) -> None:
    work = out.with_name(out.name + ".new")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    tool = os.environ.get("WASM_BINDGEN", "wasm-bindgen")
    subprocess.run([tool, str(wasm), "--target", "web", "--weak-refs", "--no-typescript", "--remove-name-section", "--out-name", "sketcher", "--out-dir", str(work)], check=True)
    built = work / "sketcher_bg.wasm"
    name = "sketcher-" + hashlib.sha256(built.read_bytes()).hexdigest()[:16]
    built.rename(work / f"{name}_bg.wasm")
    script = (work / "sketcher.js").read_text(encoding="utf-8").replace("sketcher_bg.wasm", f"{name}_bg.wasm")
    (work / f"{name}.js").write_text(script, encoding="utf-8", newline="\n")
    (work / "sketcher.js").unlink()
    page = (ROOT / "index.html").read_text(encoding="utf-8").replace("@NAME@", name)
    (work / "index.html").write_text(page, encoding="utf-8", newline="\n")
    licenses = work / "licenses"
    licenses.mkdir()
    for file in ("LICENSE-MIT", "LICENSE-APACHE", "NOTICE", "ATTRIBUTION.md", "THIRD-PARTY-LICENSES.txt"):
        shutil.copyfile(source / file, licenses / file)
    for font in (source / "crates/look/fonts").rglob("OFL.txt"):
        shutil.copyfile(font, licenses / f"{font.parent.name}-OFL.txt")
    size = (work / f"{name}_bg.wasm").stat().st_size
    (work / "build.json").write_text(json.dumps({"source": COMMIT, "wasm": f"{name}_bg.wasm", "size": size}, indent=1) + "\n", encoding="utf-8")
    if out.exists():
        shutil.rmtree(out)
    work.rename(out)
    print(f"{out}: {size / 1e6:.0f} MB")


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("source", type=Path)
    args.add_argument("--out", type=Path, default=ROOT.parent / "target" / "sketcher")
    args.add_argument("--jobs", type=int, default=5)
    given = args.parse_args()
    source = given.source.resolve()
    prepare(source)
    package(source, build(source, given.jobs), given.out.resolve())


if __name__ == "__main__":
    main()
