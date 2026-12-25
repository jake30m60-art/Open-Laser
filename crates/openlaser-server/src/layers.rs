// SPDX-License-Identifier: GPL-3.0-or-later

//! The job's layers, as `LightBurn`'s Cuts / Layers list has them: in the
//! order they run, each with its colour, whether it is output, what it does
//! to the sheet (cut through or mark), the recipe that runs it and, when it
//! has its own, its machining. Cut layers run on the job's material unless
//! given another recipe; a mark among other layers needs one of its own, or
//! to be switched off, before the job compiles.
//! Shapes move between layers, and layers can be renamed. A layer's own
//! machining is a features edit, as the job's is.
//!
//! A new job starts with everything that is simply cut on one layer: that a
//! program drew the holes and the outline on two says nothing about how they
//! are cut. The drawing's own layers can be had back.

use crate::coordinator::Coordinator;
use crate::document::RecipeView;
use crate::draft::{Draft, Snapshot, is_engraving, place};
use crate::{Error, Result};
use openlaser_compiler::settings::Settings;
use openlaser_core::features::{Features, Layer, LayerEdit, LayerMode, Machining};
use openlaser_core::geometry::{Contour, Drawing};
use openlaser_library::{Id, LayerChoice};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// The longest layer name.
const MAX_NAME: usize = 60;

/// The layer that holds the plain cuts of several of the drawing's layers.
/// The screens call it by a name in the operator's language.
pub const CUTS: &str = "Cut";

/// Words in a layer's name that say its shapes are cut.
const CUT_WORDS: [&str; 3] = ["CUT", "SCHNITT", "SCHNEID"];

/// Words that say a layer's lines are folded along or engraved.
const ENGRAVE_WORDS: [&str; 9] =
    ["BEND", "BIEG", "FALZ", "FOLD", "MARK", "GRAV", "ETCH", "SCORE", "RITZ"];

/// Words that say a layer may hold something else: lines to fold along,
/// engraving, writing, or help for drawing.
const OTHER_WORDS: [&str; 19] = [
    "BEND",
    "BIEG",
    "FALZ",
    "FOLD",
    "MARK",
    "GRAV",
    "ETCH",
    "SCORE",
    "RITZ",
    "TEXT",
    "SCHRIFT",
    "DIMENSION",
    "BEMA",
    "ANNO",
    "NOTE",
    "CENTER",
    "MITTEL",
    "HILFS",
    "CONSTR",
];

/// One layer of the job, in the order the layers run.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftLayer {
    /// Its name.
    pub name: String,
    /// Shapes on it, every copy counted.
    pub contours: usize,
    /// Whether it is cut at all.
    pub output: bool,
    /// It has what it runs under: output off, a recipe chosen, or a cut
    /// through the job's material. A mark among other layers needs its own
    /// recipe, since the material's would cut it through.
    pub chosen: bool,
    /// Its own recipe; a layer without one uses the job's material.
    pub recipe: Option<RecipeView>,
    /// Cut through, or marked on the surface.
    pub mode: LayerMode,
    /// Its colour: the operator's, else the file's; none takes the
    /// screen's cut colour or the next of its palette.
    pub color: Option<[u8; 3]>,
    /// Its own machining, over the job's.
    pub machining: Option<Machining>,
    /// The drawing's layers put together on this one; none for a layer the
    /// drawing has itself.
    pub joined: Vec<String>,
    /// It is a plain cut beside others, and could go on one layer with them.
    pub joinable: bool,
}

/// A change to the job's layers; each is one undo step.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayerChange {
    /// Moves shapes, as placed contours, to a layer, new or existing.
    Assign {
        /// Placed contours; every copy of each shape moves with it.
        contours: Vec<usize>,
        /// The layer they go to.
        layer: String,
    },
    /// Renames a layer; onto an existing name, the two join.
    Rename {
        /// Its name now.
        from: String,
        /// Its new name.
        to: String,
    },
    /// Runs a layer with the job's recipe or its own.
    Recipe {
        /// The layer.
        layer: String,
        /// A library recipe; none uses the job's.
        recipe: Option<Id>,
    },
    /// Cuts a layer, or leaves it out.
    Output {
        /// The layer.
        layer: String,
        /// Whether it is cut.
        on: bool,
    },
    /// Cuts a layer through, or marks it on the surface.
    Mode {
        /// The layer.
        layer: String,
        /// What it does.
        mode: LayerMode,
    },
    /// Colours a layer; none goes back to the file's colour.
    Color {
        /// The layer.
        layer: String,
        /// Red, green and blue.
        color: Option<[u8; 3]>,
    },
    /// Sets the order the layers run in.
    Order {
        /// Every layer, first to last.
        layers: Vec<String>,
    },
    /// Puts everything that is simply cut on one layer.
    Join {},
    /// Puts the shapes that were put together back on the layers the
    /// drawing has them on.
    Split {},
}

/// The drawing with the shapes the operator moved on their new layers.
pub(crate) fn relayered<'a>(drawing: &'a Drawing, edits: &[LayerEdit]) -> Cow<'a, Drawing> {
    if edits.is_empty() {
        return Cow::Borrowed(drawing);
    }
    let mut moved = drawing.clone();
    for edit in edits {
        if let Some(contour) = moved.contours.get_mut(edit.contour) {
            contour.layer.clone_from(&edit.layer);
        }
    }
    Cow::Owned(moved)
}

/// The sheet as the layers see it: each placed contour on its layer.
fn sheet(drawing: &Drawing, current: &Snapshot) -> Drawing {
    place(&relayered(drawing, &current.features.layer_edits), &current.placed)
}

/// Whether the shapes of a layer are cuts and nothing else, going by its
/// name and by whether any of them encloses an area. Lines that enclose
/// nothing are as likely to be folds, so they stay apart; so does a layer
/// made for a colour, since in such a file the colour says what is done.
fn plainly_cut(name: &str, encloses: bool) -> bool {
    let upper = name.to_uppercase();
    let says = |words: &[&str]| words.iter().any(|word| upper.contains(word));
    if openlaser_dxf::is_color_layer(name) {
        return false;
    }
    says(&CUT_WORDS) || (encloses && !says(&OTHER_WORDS))
}

/// Whether a layer's name says its lines are folded along or engraved.
fn engraved_by_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    let says = |words: &[&str]| words.iter().any(|word| upper.contains(word));
    says(&ENGRAVE_WORDS) && !says(&CUT_WORDS)
}

/// Sets out the layers of newly opened parts: the plain cuts on one layer,
/// bend lines and engraving marked rather than cut through.
pub(crate) fn set_out(draft: &mut Draft) {
    join_cuts(draft, false);
    let Ok(drawing) = draft.drawing().cloned() else { return };
    let images = draft.image_layers();
    let current = &mut draft.current;
    if let Some(set) = &mut current.sheets {
        let _ = set.try_for_each_layout(|_, features, _, _| {
            mark_by_name(&drawing, &images, features);
            Ok(())
        });
    }
    mark_by_name(&drawing, &images, &mut current.features);
}

/// Marks the layers whose names say so, unless the operator has set
/// something for them, or nothing else would be left to cut.
fn mark_by_name(drawing: &Drawing, images: &[String], features: &mut Features) {
    let drawn = relayered(drawing, &features.layer_edits).into_owned();
    let names = openlaser_prep::layer_order(&drawn, features);
    if names.iter().all(|name| engraved_by_name(name)) {
        return;
    }
    for name in names {
        if engraved_by_name(&name) && features.layer(&name).is_none() && !images.contains(&name) {
            features.layers.push(Layer {
                name,
                mode: LayerMode::Mark,
                color: None,
                machining: None,
            });
        }
    }
}

/// Puts everything that is simply cut on one layer, [`CUTS`], on every
/// sheet of the job, and tells whether that moved anything.
pub(crate) fn join_cuts(draft: &mut Draft, asked: bool) -> bool {
    let Ok(drawing) = draft.drawing().cloned() else { return false };
    let images = draft.image_layers();
    let current = &mut draft.current;
    if let Some(set) = &mut current.sheets {
        let choices = &current.layers;
        // Each sheet has the layers its shapes were moved to written down.
        let _ = set.try_for_each_layout(|_, features, _, _| {
            join(&drawing, &images, features, &mut choices.clone(), asked);
            Ok(())
        });
    }
    join(&drawing, &images, &mut current.features, &mut current.layers, asked)
}

/// The layers of `drawn` that belong together on [`CUTS`], the shapes on
/// them being plain cuts; none when there is nothing to put together. Bend
/// lines, engraving and pictures stay apart, and so does every layer that
/// runs differently from the rest; unless `asked` for, also each one the
/// operator has set something for or moved shapes to.
fn plain_cuts(
    drawn: &Drawing,
    images: &[String],
    features: &Features,
    choices: &[LayerChoice],
    asked: bool,
) -> BTreeSet<String> {
    let runs_as_the_job = |name: &str| {
        !images.iter().any(|image| image == name)
            && !features.skip_layers.iter().any(|skipped| skipped == name)
            && !choices.iter().any(|c| c.layer == name && c.recipe.is_some())
            && features
                .layer(name)
                .is_none_or(|l| l.mode == LayerMode::Cut && l.machining.is_none())
    };
    let by_hand = |name: &str| {
        features.layer(name).is_some() || features.layer_edits.iter().any(|e| e.layer == name)
    };
    let mut encloses: Vec<bool> = drawn.contours.iter().map(Contour::is_closed).collect();
    for outline in openlaser_prep::outlines(&drawn.contours) {
        outline.pieces.into_iter().for_each(|piece| encloses[piece] = true);
    }
    let mut layers = BTreeMap::<&str, bool>::new();
    for (contour, encloses) in drawn.contours.iter().zip(encloses) {
        *layers.entry(&contour.layer).or_default() |= encloses;
    }
    let there = layers.remove(CUTS).is_some();
    if there && !runs_as_the_job(CUTS) {
        return BTreeSet::new();
    }
    let plain: BTreeSet<String> = layers
        .into_iter()
        .filter(|&(name, encloses)| {
            plainly_cut(name, encloses) && runs_as_the_job(name) && (asked || !by_hand(name))
        })
        .map(|(name, _)| name.to_owned())
        .collect();
    if plain.len() < 2 && !there { BTreeSet::new() } else { plain }
}

/// Puts the plain cuts of one sheet on [`CUTS`].
fn join(
    drawing: &Drawing,
    images: &[String],
    features: &mut Features,
    choices: &mut Vec<LayerChoice>,
    asked: bool,
) -> bool {
    let drawn = relayered(drawing, &features.layer_edits).into_owned();
    let plain = plain_cuts(&drawn, images, features, choices, asked);
    if plain.is_empty() {
        return false;
    }
    for (source, contour) in drawn.contours.iter().enumerate() {
        if plain.contains(&contour.layer) {
            move_shape(features, drawing, source, CUTS);
        }
    }
    features.layers.retain(|l| !plain.contains(&l.name));
    choices.retain(|c| !plain.contains(&c.layer));
    true
}

/// The drawing's layers whose shapes lie on [`CUTS`] now.
fn joined(drawing: &Drawing, features: &Features) -> Vec<String> {
    let mut names: Vec<String> = features
        .layer_edits
        .iter()
        .filter(|edit| edit.layer == CUTS)
        .filter_map(|edit| drawing.contours.get(edit.contour).map(|c| c.layer.clone()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The job's layers, in the order they run.
pub(crate) fn view(draft: &Draft) -> Vec<DraftLayer> {
    let Ok(drawing) = draft.drawing() else { return Vec::new() };
    let current = &draft.current;
    let sheet = sheet(drawing, current);
    let colors = draft.sources().map_or(&[][..], |s| s.colors());
    // An image layer engraves until the operator says otherwise.
    let features = draft.features_with_images();
    let order = openlaser_prep::layer_order(&sheet, &features);
    let outputs = order.iter().filter(|name| !features.skip_layers.contains(name)).count();
    let plain = if order.len() > 1 {
        let drawn = relayered(drawing, &current.features.layer_edits);
        plain_cuts(&drawn, &draft.image_layers(), &features, &current.layers, true)
    } else {
        BTreeSet::new()
    };
    order
        .into_iter()
        .map(|name| {
            let output = !features.skip_layers.contains(&name);
            let choice = current.layers.iter().find(|c| c.layer == name);
            let table = features.layer(&name);
            let mode = table.map_or(LayerMode::Cut, |l| l.mode);
            DraftLayer {
                contours: sheet.contours.iter().filter(|c| c.layer == name).count(),
                output,
                chosen: !output || choice.is_some() || mode == LayerMode::Cut || outputs < 2,
                recipe: choice.and_then(|c| c.recipe.as_ref()).map(RecipeView::new),
                mode,
                color: table
                    .and_then(|l| l.color)
                    .or_else(|| colors.iter().find(|c| c.layer == name).map(|c| c.color)),
                machining: table.and_then(|l| l.machining.clone()),
                joined: if name == CUTS { joined(drawing, &features) } else { Vec::new() },
                joinable: plain.contains(&name),
                name,
            }
        })
        .collect()
}

/// Why the job cannot compile yet: every cut runs on the job's material,
/// but a mark among other layers needs its own recipe, or to be switched
/// off. Calibration coupons are OpenLaser's own drawing, one layer per
/// coupon, all on the job's recipe.
pub(crate) fn unchosen(draft: &Draft) -> Option<String> {
    if draft.calibration {
        return None;
    }
    let layers = view(draft);
    let missing: Vec<&str> = layers.iter().filter(|l| !l.chosen).map(|l| l.name.as_str()).collect();
    match missing.as_slice() {
        [] => None,
        [one] => Some(format!("choose a recipe for the mark layer {one}, or turn it off")),
        many => Some(format!(
            "choose a recipe for the mark layers {}, or turn them off",
            many.join(", ")
        )),
    }
}

/// Which recipe cuts each prepared contour: none for the job's own, or an
/// index into `settings`, the layers' own recipes bound.
#[derive(Clone, Debug, Default)]
pub struct Layered {
    /// The layers' own recipes, bound.
    pub settings: Vec<Settings>,
    /// Per prepared contour, its recipe among `settings`, or the job's.
    pub contours: Vec<Option<usize>>,
}

impl Layered {
    /// Per contour, the settings it runs under; none when every contour
    /// uses the job's recipe.
    #[must_use]
    pub fn processes<'a>(&'a self, job: &'a Settings) -> Option<Vec<&'a Settings>> {
        self.contours
            .iter()
            .any(Option::is_some)
            .then(|| self.contours.iter().map(|at| at.map_or(job, |i| &self.settings[i])).collect())
    }
}

/// The layers' own recipes bound with `bind`, and which one cuts each
/// prepared contour, by the layer its preview names. The job's passes cut
/// through: what is only engraved beside the cuts is engraved once.
pub(crate) fn layered(
    draft: &Draft,
    prepared: &crate::draft::Prepared,
    bind: impl Fn(&openlaser_library::Recipe) -> Result<Settings>,
) -> Result<Layered> {
    if let Some(reason) = unchosen(draft) {
        return Err(Error::Refused(reason));
    }
    let job = draft.current.recipe.as_ref().map(|r| r.laser);
    let cuts = draft.current.recipe.as_ref().is_some_and(|r| !is_engraving(r));
    let mut layered = Layered::default();
    let mut bound: Vec<&str> = Vec::new();
    for choice in &draft.current.layers {
        let Some(recipe) = &choice.recipe else { continue };
        if job.is_some_and(|laser| laser != recipe.laser) {
            return Err(Error::Refused(format!(
                "layer {}'s recipe is for the other laser",
                choice.layer
            )));
        }
        let mut settings = bind(recipe)?;
        let marks = |l: &Layer| l.name == choice.layer && l.mode == LayerMode::Mark;
        if draft.current.features.layers.iter().any(marks) || (cuts && is_engraving(recipe)) {
            settings.cut_passes = 1;
        }
        layered.settings.push(settings);
        bound.push(&choice.layer);
    }
    if prepared.preview.contours.iter().any(|c| c.layer == openlaser_prep::sections::MARK_LAYER) {
        let crosses = bind(&crate::sections::mark_in_job(draft)?)?;
        layered.settings.push(Settings { cut_passes: 1, ..crosses });
        bound.push(openlaser_prep::sections::MARK_LAYER);
    }
    layered.contours = prepared
        .preview
        .contours
        .iter()
        .map(|c| bound.iter().position(|layer| *layer == c.layer))
        .collect();
    Ok(layered)
}

fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(Error::Request(format!("name the layer in 1–{MAX_NAME} characters")));
    }
    Ok(name.to_owned())
}

/// The layer table with every layer in it, in the order they run now, so
/// the order the operator sees is the order that is kept.
fn table<'a>(features: &'a mut Features, sheet: &Drawing, name: &str) -> Result<&'a mut Layer> {
    let order = openlaser_prep::layer_order(sheet, features);
    if !order.iter().any(|l| l == name) {
        return Err(Error::Missing(format!("there is no layer {name}")));
    }
    let mut layers = Vec::with_capacity(order.len());
    for layer in order {
        let entry = features.layers.iter().find(|l| l.name == layer).cloned();
        layers.push(entry.unwrap_or(Layer {
            name: layer,
            mode: LayerMode::Cut,
            color: None,
            machining: None,
        }));
    }
    features.layers = layers;
    features
        .layers
        .iter_mut()
        .find(|l| l.name == name)
        .ok_or_else(|| Error::Missing(format!("there is no layer {name}")))
}

impl Coordinator {
    /// Changes the job's layers as one undo step.
    pub fn change_layers(&mut self, change: LayerChange) -> Result<()> {
        let chosen = match &change {
            LayerChange::Recipe { recipe: Some(id), .. } => Some(self.library.recipe(id)?.clone()),
            _ => None,
        };
        let draft =
            self.draft.as_mut().ok_or_else(|| Error::Refused("open a part first".into()))?;
        let drawing = draft.drawing()?.clone();
        if matches!(change, LayerChange::Join {}) {
            let before = draft.current.clone();
            if !join_cuts(draft, true) {
                return Err(Error::Refused("there are no layers to put together".into()));
            }
            let after = std::mem::replace(&mut draft.current, before);
            draft.remember();
            draft.current = after;
            self.reprepare();
            return Ok(());
        }
        let mut next = draft.current.clone();
        // An image layer keeps engraving when another of its settings changes.
        crate::draft::engrave_images(&mut next.features, &draft.image_layers());
        let sheet = sheet(&drawing, &next);
        match change {
            LayerChange::Assign { contours, layer } => {
                let layer = check_name(&layer)?;
                for placed in contours {
                    let source = next
                        .placed
                        .get(placed)
                        .ok_or_else(|| Error::Request("select shapes on the drawing".into()))?
                        .source;
                    move_shape(&mut next.features, &drawing, source, &layer);
                }
            }
            LayerChange::Rename { from, to } => rename(&mut next, &drawing, &from, &to)?,
            LayerChange::Recipe { layer, .. } => {
                if let (Some(recipe), Some(job)) = (&chosen, &next.recipe)
                    && recipe.laser != job.laser
                {
                    return Err(Error::Request("choose a recipe for this job's laser".into()));
                }
                next.layers.retain(|c| c.layer != layer);
                next.layers.push(LayerChoice { layer, recipe: chosen });
            }
            LayerChange::Output { layer, on } => {
                next.features.skip_layers.retain(|l| *l != layer);
                if !on {
                    next.features.skip_layers.push(layer);
                }
            }
            LayerChange::Mode { layer, mode } => {
                table(&mut next.features, &sheet, &layer)?.mode = mode;
            }
            LayerChange::Color { layer, color } => {
                table(&mut next.features, &sheet, &layer)?.color = color;
            }
            LayerChange::Order { layers } => {
                let mut listed = layers.clone();
                listed.sort();
                let mut present = openlaser_prep::layer_order(&sheet, &next.features);
                present.sort();
                if listed != present {
                    return Err(Error::Request("list every layer once to reorder them".into()));
                }
                table(&mut next.features, &sheet, &layers[0])?;
                let mut ordered = Vec::with_capacity(layers.len());
                for name in layers {
                    if let Some(at) = next.features.layers.iter().position(|l| l.name == name) {
                        ordered.push(next.features.layers.remove(at));
                    }
                }
                next.features.layers = ordered;
            }
            LayerChange::Join {} => {}
            LayerChange::Split {} => split(&mut next, &drawing)?,
        }
        draft.remember();
        draft.current = next;
        self.reprepare();
        Ok(())
    }
}

/// Puts the shapes on [`CUTS`] back on the drawing's own layers. Those are
/// written down as the operator's, so parts added later leave them apart.
fn split(next: &mut Snapshot, drawing: &Drawing) -> Result<()> {
    if joined(drawing, &next.features).is_empty() {
        return Err(Error::Refused("the drawing has no other layers".into()));
    }
    next.features.layer_edits.retain(|edit| edit.layer != CUTS);
    let sheet = sheet(drawing, next);
    let order = openlaser_prep::layer_order(&sheet, &next.features);
    if let Some(first) = order.first() {
        table(&mut next.features, &sheet, first)?;
    }
    next.layers.retain(|c| order.contains(&c.layer));
    Ok(())
}

/// Renames a layer everywhere the job names it: its shapes, whether it is
/// output, its recipe and its table entry. Onto an existing name the two
/// layers join, and the one kept keeps its settings.
fn rename(next: &mut Snapshot, drawing: &Drawing, from: &str, to: &str) -> Result<()> {
    let to = check_name(to)?;
    let moved = relayered(drawing, &next.features.layer_edits);
    let sources: Vec<usize> =
        (0..moved.contours.len()).filter(|&i| moved.contours[i].layer == from).collect();
    if sources.is_empty() {
        return Err(Error::Missing(format!("there is no layer {from}")));
    }
    for source in sources {
        move_shape(&mut next.features, drawing, source, &to);
    }
    let joins = next.features.layer(&to).is_some() || next.layers.iter().any(|c| c.layer == to);
    let skipped = next.features.skip_layers.iter().any(|l| l == from);
    next.features.skip_layers.retain(|l| l != from && *l != to);
    if skipped {
        next.features.skip_layers.push(to.clone());
    }
    if joins {
        next.layers.retain(|c| c.layer != from);
        next.features.layers.retain(|l| l.name != from);
    } else {
        if let Some(choice) = next.layers.iter_mut().find(|c| c.layer == from) {
            choice.layer.clone_from(&to);
        }
        if let Some(layer) = next.features.layers.iter_mut().find(|l| l.name == from) {
            layer.name = to;
        }
    }
    Ok(())
}

/// Puts one drawing contour on `layer`, and forgets the change when that
/// is the layer the drawing gives it.
fn move_shape(features: &mut Features, drawing: &Drawing, source: usize, layer: &str) {
    features.layer_edits.retain(|e| e.contour != source);
    if drawing.contours.get(source).is_some_and(|c| c.layer != layer) {
        features.layer_edits.push(LayerEdit { contour: source, layer: layer.to_owned() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openlaser_core::geometry::{Contour, Curve, Point};

    fn line(layer: &str, y: f64, length: f64) -> Contour {
        Contour {
            layer: layer.into(),
            curves: vec![Curve::Line { start: Point::new(0., y), end: Point::new(length, y + 1.) }],
        }
    }

    #[test]
    fn moved_shapes_take_their_new_layer_and_the_rest_keep_theirs() {
        let drawing = Drawing { contours: vec![line("0", 0., 10.), line("0", 5., 10.)] };
        assert!(matches!(relayered(&drawing, &[]), Cow::Borrowed(_)));
        let edits = [LayerEdit { contour: 1, layer: "Bend".into() }];
        let moved = relayered(&drawing, &edits);
        assert_eq!(moved.contours[0].layer, "0");
        assert_eq!(moved.contours[1].layer, "Bend");
        let mut features = Features { layer_edits: edits.to_vec(), ..Features::default() };
        move_shape(&mut features, &drawing, 1, "0");
        assert!(features.layer_edits.is_empty(), "back on its own layer, nothing to remember");
    }

    #[test]
    fn a_layers_name_and_shapes_tell_whether_it_is_plainly_cut() {
        for name in ["0", "OUTER_PROFILES", "SCHNITT_AUSSEN", "Sichtbar (ISO)", "Layer 1"] {
            assert!(plainly_cut(name, true), "{name}");
        }
        assert!(plainly_cut("SCHNITT_BIEGUNG", true), "slots along a bend are cut");
        assert!(plainly_cut("Cut", false), "its name says so, whatever is drawn on it");
        for name in ["BEND", "BEND_EXTENT", "BEND_MARK", "GRAVUR_TEXT", "Biegelinien", "Etch"] {
            assert!(!plainly_cut(name, true), "{name}");
        }
        assert!(!plainly_cut("0", false), "lines that enclose nothing may be folds");
        for name in ["0 Red", "SCHNITT Light grey", "#FF0000", "0 #1A2B3C"] {
            assert!(!plainly_cut(name, true), "{name}: the colour says what is done");
        }
    }

    #[test]
    fn a_change_to_one_layer_keeps_every_layer_in_the_order_they_run() {
        let sheet = Drawing { contours: vec![line("Big", 0., 50.), line("Small", 5., 5.)] };
        let mut features = Features::default();
        table(&mut features, &sheet, "Big").unwrap().mode = LayerMode::Mark;
        let names: Vec<_> = features.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Small", "Big"], "the order seen is the order kept");
        assert_eq!(features.mode("Big"), LayerMode::Mark);
        assert!(table(&mut features, &sheet, "Nope").is_err());
    }
}
