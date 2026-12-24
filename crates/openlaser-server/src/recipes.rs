// SPDX-License-Identifier: GPL-3.0-or-later

//! Recipes from the vendor's files: a material library recipe file, or a
//! layer bank of the machine's own backup.
//!
//! The vendor names library files `<material>-<thickness>MM_<process>`,
//! with spaces or a lower-case `mm` here and there, and writes the
//! operator's note into the bank. The prototype kept the file stem as the
//! material and left the thickness unset; this reads the vendor's pattern
//! where it is followed and leaves the rest for the operator to edit.

use openlaser_core::LaserMode;
use openlaser_library::{Id, Recipe};
use openlaser_xml::document::Attributes;
use openlaser_xml::{Bundle, layer_file};

use crate::{Error, Result};

pub mod setup;

use setup::HeadSetup;

/// What a vendor recipe file would add, for the operator to review before
/// anything is saved.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct RecipePreview {
    /// The file's name.
    pub file_name: String,
    /// The material read from the name, or the whole name.
    pub name: String,
    /// Which laser the bank is for.
    pub laser: LaserMode,
    /// The sheet thickness read from the name, 0 when it is not there.
    pub thickness_mm: f64,
    /// The assist gas, named as the library names it.
    pub gas: String,
    /// The vendor layer bank.
    pub layer: u8,
    /// The process words from the name.
    pub tags: Vec<String>,
    /// The vendor's note.
    pub note: String,
    /// The nozzle, focus and lens read from the note and names.
    pub setup: HeadSetup,
    /// The headline values.
    pub summary: crate::document::RecipeSummary,
    /// The file's hash.
    pub sha256: String,
    /// A recipe already imported from these exact bytes.
    pub existing: Option<Id>,
}

impl RecipePreview {
    /// The preview of `recipe`, read from a file with hash `sha256`.
    #[must_use]
    pub fn new(recipe: &Recipe, sha256: String, existing: Option<Id>) -> Self {
        Self {
            file_name: recipe.file_name.clone().unwrap_or_default(),
            name: recipe.name.clone(),
            laser: recipe.laser,
            thickness_mm: recipe.thickness_mm,
            gas: recipe.gas.clone(),
            layer: recipe.layer,
            tags: recipe.tags.clone(),
            note: recipe.note.clone(),
            setup: HeadSetup::of(&recipe.attributes),
            summary: crate::document::RecipeSummary::of_recipe(recipe),
            sha256,
            existing,
        }
    }
}

/// A recipe from a vendor recipe file.
pub fn from_file(file_name: &str, bytes: &[u8]) -> Result<Recipe> {
    let file = layer_file::parse(bytes).map_err(|e| Error::Request(format!("{file_name}: {e}")))?;
    let stem = file_name.rsplit_once('.').map_or(file_name, |(stem, _)| stem);
    let (short, process) =
        stem.split_once('_').map_or((stem, ""), |(short, process)| (short, process));
    let (name, thickness_mm, rest) = material(short);
    let tags = [process, rest].into_iter().map(clean).filter(|s| !s.is_empty()).collect();
    let gas = gas(stem, &file.attributes);
    let mut recipe = recipe(
        name,
        thickness_mm,
        gas,
        file.laser,
        file.bank,
        file.attributes,
        Some(file_name),
        tags,
    );
    read_setup(&mut recipe.attributes, stem);
    Ok(recipe)
}

/// A recipe from a layer bank of the machine files, named by the operator.
pub fn from_bank(
    bundle: &Bundle,
    laser: LaserMode,
    bank: u8,
    name: &str,
    thickness_mm: f64,
) -> Result<Recipe> {
    let attributes = bundle.group(&layer_file::group(laser, bank), "GP")?.clone();
    let words = attributes.get("LayerFileName").cloned().unwrap_or_default();
    let gas = gas(&words, &attributes);
    let mut recipe =
        recipe(name.to_owned(), thickness_mm, gas, laser, bank, attributes, None, Vec::new());
    read_setup(&mut recipe.attributes, "");
    Ok(recipe)
}

#[allow(clippy::too_many_arguments, reason = "the two sources fill the same record")]
fn recipe(
    name: String,
    thickness_mm: f64,
    gas: String,
    laser: LaserMode,
    bank: u8,
    attributes: Attributes,
    file_name: Option<&str>,
    tags: Vec<String>,
) -> Recipe {
    let mut attributes = attributes;
    pressures_in_bar(&mut attributes);
    Recipe {
        id: Id::from(""),
        name,
        laser,
        thickness_mm,
        gas,
        layer: bank,
        note: attributes.get("Note").map(|note| note.trim().to_owned()).unwrap_or_default(),
        attributes,
        film: None,
        source_sha256: None,
        tags,
        file_name: file_name.map(str::to_owned),
        photo: None,
        favourite: false,
        created: 0,
        updated: 0,
    }
}

/// Gweike writes air and nitrogen pressures in megapascal: a cut at 0.85 is
/// 8.5 bar. Below 2 such a pressure can only be megapascal, so it is turned into
/// bar; oxygen (gas type 1), which does cut below 1 bar, is left alone.
fn pressures_in_bar(attributes: &mut Attributes) {
    let stages = (0..5).map(|i| (format!("DrillGasPressure{i}"), format!("DrillGasType{i}")));
    for (pressure, gas) in
        std::iter::once(("CutAirPressure".to_owned(), "CutGasType".to_owned())).chain(stages)
    {
        if matches!(attributes.get(&gas).map(|g| g.trim()), None | Some("0" | "1")) {
            continue;
        }
        let Some(value) = attributes.get(&pressure).and_then(|v| v.trim().parse::<f64>().ok())
        else {
            continue;
        };
        if value > 0. && value < 2. {
            let bar = (value * 10_000.).round() / 1000.;
            attributes.insert(pressure, bar.to_string());
        }
    }
}

/// The head setup the note, the layer name and the file name state, added
/// where the attributes do not already hold it. Every controller field,
/// `CutFocusPos` included, stays as the file has it.
fn read_setup(attributes: &mut Attributes, stem: &str) {
    let note = attributes.get("Note").cloned().unwrap_or_default();
    let layer = attributes.get("LayerFileName").cloned().unwrap_or_default();
    HeadSetup::read(&[&note, &layer, stem]).apply(attributes, false);
}

/// The material name, the thickness and whatever follows, from the
/// vendor's `<material>-<thickness>MM` pattern; the whole text as the name
/// and no thickness when the pattern is not there.
fn material(short: &str) -> (String, f64, &str) {
    let lower = short.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("mm") {
        let end = from + at;
        let start = lower[..end].trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        if let Ok(value) = lower[start..end].parse::<f64>()
            && value > 0.
        {
            let name = clean(&short[..start]);
            return (if name.is_empty() { clean(short) } else { name }, value, &short[end + 2..]);
        }
        from = end + 2;
    }
    (clean(short), 0., "")
}

/// Text without the separators the vendor pads names with.
fn clean(text: &str) -> String {
    text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '_')).to_owned()
}

/// The controller's six gas selections, low pressure then high, as the
/// vendor orders them.
pub const GAS: [&str; 6] = ["Low Air", "Low O₂", "Low N₂", "High Air", "High O₂", "High N₂"];

/// Marks a CO2 recipe already moved by [`co2_on_fiber_valve`].
pub const CO2_VALVE_MARK: &str = "OpenLaserCo2Valve";

/// CO2 once blew only High Air, so its recipes say High Air whatever the
/// machine cuts with. CO2 now takes the fiber's gas valves: once, each CO2
/// recipe still on High Air moves to the selection most fiber recipes cut
/// with (oxygen aside), so it blows where the fiber does. Returns how many moved.
pub fn co2_on_fiber_valve(library: &mut openlaser_library::Library) -> usize {
    let mut counts = [0usize; 6];
    for recipe in library.recipes().filter(|r| r.laser == LaserMode::Fiber) {
        if let Some(g) =
            recipe.attributes.get("CutGasType").and_then(|g| g.trim().parse::<usize>().ok())
            && g < 6
            && g != 1
            && g != 4
        {
            counts[g] += 1;
        }
    }
    let target =
        (0..6).max_by_key(|&g| (counts[g], usize::from(g == 3))).filter(|&g| counts[g] > 0);
    let pending: Vec<Id> = library
        .recipes()
        .filter(|r| r.laser == LaserMode::Co2 && !r.attributes.contains_key(CO2_VALVE_MARK))
        .map(|r| r.id.clone())
        .collect();
    let mut moved = 0;
    for id in pending {
        let result = library.update_recipe(&id, |recipe| {
            let on_high_air = recipe.attributes.get("CutGasType").is_none_or(|g| g.trim() == "3");
            if let (true, Some(target)) = (on_high_air, target) {
                recipe.attributes.insert("CutGasType".into(), target.to_string());
                recipe.gas = GAS[target].into();
                moved += 1;
            }
            recipe.attributes.insert(CO2_VALVE_MARK.into(), "1".into());
        });
        if let Err(error) = result {
            tracing::warn!(%error, %id, "a CO2 recipe could not be moved onto the fiber's gas valve");
        }
    }
    moved
}

/// The gas selection's name: `selector` 0 to 5.
#[must_use]
pub fn gas_name(selector: &str) -> String {
    selector
        .parse::<usize>()
        .ok()
        .and_then(|i| GAS.get(i))
        .map_or_else(|| format!("Controller gas {selector}"), |name| (*name).to_owned())
}

/// The assist gas by name. The vendor's file names say AIR, N2 or O2;
/// otherwise the bank's gas selector names it.
fn gas(words: &str, attributes: &Attributes) -> String {
    let upper = words.to_ascii_uppercase();
    let word = |w: &str| upper.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == w);
    if word("AIR") {
        "Air".into()
    } else if word("N2") || word("NITROGEN") {
        "N2".into()
    } else if word("O2") || word("OXYGEN") {
        "O2".into()
    } else {
        attributes.get("CutGasType").map_or_else(|| "Unassigned".into(), |s| gas_name(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn co2_imports_keep_their_gas_as_fiber_does() {
        let source = br#"<ParameterRoot><PCO2LayerParam1><GP CutSpeed="50" CutGasType="5" /></PCO2LayerParam1></ParameterRoot>"#;
        let imported = from_file("Basswood-3MM_CO2 CUTTING.xml", source).unwrap();
        assert_eq!(imported.gas, "High N₂");
        assert_eq!(imported.attributes["CutGasType"], "5");
    }

    #[test]
    fn co2_recipes_on_high_air_move_once_to_the_fibers_valve() {
        let dir = std::env::temp_dir().join(format!("openlaser-co2-valve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut library = openlaser_library::Library::open(&dir).unwrap();
        let add = |library: &mut openlaser_library::Library, name: &str, laser, gas: &str| {
            let attributes = Attributes::from([("CutGasType".to_owned(), gas.to_owned())]);
            library
                .add_recipe(recipe(
                    name.into(),
                    1.,
                    gas_name(gas),
                    laser,
                    1,
                    attributes,
                    None,
                    Vec::new(),
                ))
                .unwrap()
                .id
        };
        for (name, gas) in
            [("Air", "5"), ("N2", "5"), ("O2", "1"), ("O2 thick", "1"), ("O2 more", "1")]
        {
            add(&mut library, name, LaserMode::Fiber, gas);
        }
        let pump = add(&mut library, "Plywood", LaserMode::Co2, "3");
        let chosen = add(&mut library, "Acrylic", LaserMode::Co2, "0");
        assert_eq!(co2_on_fiber_valve(&mut library), 1, "oxygen is not what fiber blows with");
        assert_eq!(library.recipe(&pump).unwrap().attributes["CutGasType"], "5");
        assert_eq!(library.recipe(&pump).unwrap().gas, "High N₂");
        assert_eq!(library.recipe(&chosen).unwrap().attributes["CutGasType"], "0");
        // Chosen again after the move, High Air stays.
        library
            .update_recipe(&pump, |r| {
                r.attributes.insert("CutGasType".into(), "3".into());
            })
            .unwrap();
        assert_eq!(co2_on_fiber_valve(&mut library), 0);
        assert_eq!(library.recipe(&pump).unwrap().attributes["CutGasType"], "3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_engravings_read_as_engraving_recipes() {
        for (material, name, bytes) in crate::defaults::ENGRAVINGS {
            let recipe = from_file(name, bytes).unwrap();
            assert_eq!(recipe.attributes["OpenLaserProcess"], "engrave", "{material}");
            assert!(recipe.thickness_mm.abs() < f64::EPSILON, "{material}");
            assert_eq!(recipe.attributes["OpenLaserFillOverscan"], "5", "{material}");
        }
    }

    #[test]
    fn gweike_mpa_pressures_import_in_bar_and_oxygen_stays() {
        let nitrogen = br#"<ParameterRoot><PLayerParam1><GP CutGasType="5" CutAirPressure="0.84999999999999998" DrillGasType0="5" DrillGasPressure0="0.8" DrillGasType1="5" DrillGasPressure1="5" DrillGasType2="0" DrillGasPressure2="0.5" /></PLayerParam1></ParameterRoot>"#;
        let n = from_file("SS1.0mm 1.5S F-2 N2.xml", nitrogen).unwrap().attributes;
        assert_eq!(n["CutAirPressure"], "8.5");
        assert_eq!(n["DrillGasPressure0"], "8");
        assert_eq!(n["DrillGasPressure1"], "5");
        assert_eq!(n["DrillGasPressure2"], "0.5");
        let oxygen = br#"<ParameterRoot><PLayerParam1><GP CutGasType="1" CutAirPressure="0.4" /></PLayerParam1></ParameterRoot>"#;
        assert_eq!(
            from_file("Carbon 3.0mm 1.2D O2.xml", oxygen).unwrap().attributes["CutAirPressure"],
            "0.4"
        );
    }

    #[test]
    fn original_mlaser_xml_imports_without_optional_manual_setup() {
        let source = br#"<ParameterRoot><PLayerParam1><GP CutSpeed="50" CutFocusPos="0" CutGasType="5" Note="Original vendor note" /></PLayerParam1></ParameterRoot>"#;
        let imported = from_file("SS-2MM_N2 CUTTING.xml", source).unwrap();
        assert!((imported.thickness_mm - 2.).abs() < f64::EPSILON);
        assert_eq!(imported.gas, "N2");
        assert_eq!(imported.attributes["CutSpeed"], "50");
        assert_eq!(imported.attributes["CutFocusPos"], "0");
        assert!(!imported.attributes.contains_key("OpenLaserNozzleDiameter"));
        assert!(!imported.attributes.contains_key("OpenLaserManualFocus"));
    }

    /// The vendor's naming patterns: material and thickness before `MM`,
    /// the process after the underscore, the gas from the words, and a
    /// name without the pattern kept whole.
    #[test]
    fn names_follow_the_vendors_pattern() {
        assert_eq!(material("SS-2MM"), ("SS".into(), 2., ""));
        assert_eq!(material("AL 1MM"), ("AL".into(), 1., ""));
        assert_eq!(material("SS1.0mm 1.5S F-3 N2"), ("SS".into(), 1., " 1.5S F-3 N2"));
        assert_eq!(material("AL-3MM-MARKING"), ("AL".into(), 3., "-MARKING"));
        assert_eq!(material("1mm"), ("1mm".into(), 1., ""));
        assert_eq!(material("SIX-IN-ONE"), ("SIX-IN-ONE".into(), 0., ""));
        let selector = Attributes::from([("CutGasType".to_owned(), "5".to_owned())]);
        assert_eq!(gas("SS-2MM_AIR CUTTING", &selector), "Air");
        assert_eq!(gas("SS-2MM_N2 CUTTING", &selector), "N2");
        assert_eq!(gas("CS-3MM_O2 CUTTING", &selector), "O2");
        assert_eq!(gas("ACRYLIC-5MM_CO2-CUTTING", &selector), "High N₂");
        assert_eq!(gas("SIX-IN-ONE", &Attributes::new()), "Unassigned");
        assert_eq!(gas_name("1"), "Low O₂");
        assert_eq!(gas_name("7"), "Controller gas 7");
    }

    /// A vendor recipe file becomes a recipe with its bank, note and tags.
    #[test]
    fn a_recipe_file_reads_as_a_recipe() {
        let bytes = b"<ParameterRoot>\n<PLayerParam11>\n<GP CutSpeed=\"100\" CutGasType=\"5\" Note=\"NOZZLE---SINGLE-2.0\n\" LayerFileName=\"x\"/>\n</PLayerParam11>\n</ParameterRoot>\n";
        let recipe = from_file("SS-2MM_AIR CUTTING.xml", bytes).unwrap();
        assert_eq!(
            (recipe.name.as_str(), recipe.thickness_mm, recipe.gas.as_str()),
            ("SS", 2., "Air")
        );
        assert_eq!((recipe.laser, recipe.layer), (LaserMode::Fiber, 11));
        assert_eq!(recipe.tags, vec!["AIR CUTTING".to_owned()]);
        assert_eq!(recipe.note, "NOZZLE---SINGLE-2.0");
        assert_eq!(recipe.file_name.as_deref(), Some("SS-2MM_AIR CUTTING.xml"));
        assert!(from_file("plain.xml", b"<ParameterRoot/>").is_err());
    }
}
