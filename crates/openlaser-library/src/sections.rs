// SPDX-License-Identifier: GPL-3.0-or-later

//! A job longer than the machine's Y travel, cut in sections with the sheet
//! pushed on between them: how it is divided, and how far it has got.

use crate::Recipe;
use serde::{Deserialize, Serialize};

/// Where the sheet lay for a section, to go back to it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// What the machine adds to a drawing coordinate.
    pub offset: [f64; 2],
    /// The point the sheet is turned about, in machine millimetres.
    pub corner: Option<[f64; 2]>,
    /// The sheet's angle, degrees counter-clockwise.
    pub angle_deg: Option<f64>,
    /// The job origin, in machine millimetres.
    pub origin: [f64; 2],
}

/// How a job is divided and how far it has got.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sections {
    /// The longest stretch of the drawing one section covers, millimetres.
    pub max_length: f64,
    /// How far the pieces of a divided contour overlap past a boundary.
    pub overlap: f64,
    /// How much sheet lies around the drawing, for the crosses.
    pub edge: f64,
    /// The width of a cross.
    pub mark_size: f64,
    /// Boundaries set by hand; worked out when absent.
    #[serde(default)]
    pub boundaries: Option<Vec<f64>>,
    /// The two crosses past each boundary, set by hand; worked out when
    /// absent.
    #[serde(default)]
    pub marks: Option<Vec<[[f64; 2]; 2]>>,
    /// While a sheet is under way its boundaries and crosses are fixed:
    /// whether each had been set by hand, and so stays for the next sheet.
    #[serde(default)]
    pub by_hand: [bool; 2],
    /// The recipe that engraves the crosses, as it was when chosen, with the
    /// operator's own values in it.
    #[serde(default)]
    pub mark: Option<Recipe>,
    /// The section shown, and cut next.
    #[serde(default)]
    pub active: usize,
    /// How many sections are cut.
    #[serde(default)]
    pub done: usize,
    /// A sheet is under way: its first section was cut. The division is
    /// fixed until a new sheet is started.
    #[serde(default)]
    pub started: bool,
    /// The crosses found on the pushed sheet, in machine millimetres.
    #[serde(default)]
    pub found: [Option<[f64; 2]>; 2],
    /// The sheet's place for the active section is known from both crosses.
    #[serde(default)]
    pub aligned: bool,
    /// Where the sheet lay for the section cut last.
    #[serde(default)]
    pub before: Option<Place>,
    /// Where the sheet was found to lie for the active section: it was
    /// pushed on already, also while its crosses are looked for once more.
    #[serde(default)]
    pub lies: Option<[f64; 2]>,
    /// Another job was open since the sheet lay for certain where it is taken
    /// to lie: it may have been off the table.
    #[serde(default)]
    pub left: bool,
    /// The fixed origin the first section was cut at, as at a stop on the
    /// table: the next sheet is laid there too. None when it was the head's
    /// place.
    #[serde(default)]
    pub first: Option<[f64; 2]>,
}

impl Default for Sections {
    fn default() -> Self {
        Self {
            max_length: 850.,
            overlap: 1.,
            edge: 20.,
            mark_size: 10.,
            boundaries: None,
            marks: None,
            by_hand: [false; 2],
            mark: None,
            active: 0,
            done: 0,
            started: false,
            found: [None; 2],
            aligned: false,
            before: None,
            lies: None,
            left: false,
            first: None,
        }
    }
}

impl Sections {
    /// The division alone, without the progress of one sheet, as a saved
    /// job keeps it. What was only fixed for that sheet is worked out anew.
    #[must_use]
    pub fn design(&self) -> Self {
        let [boundaries, marks] = if self.started { self.by_hand } else { [true; 2] };
        Self {
            boundaries: self.boundaries.clone().filter(|_| boundaries),
            marks: self.marks.clone().filter(|_| marks),
            by_hand: [false; 2],
            active: 0,
            done: 0,
            started: false,
            found: [None; 2],
            aligned: false,
            before: None,
            lies: None,
            left: false,
            first: None,
            ..self.clone()
        }
    }

    /// Whether the section cut last can be taken up again: the sheet has not
    /// been moved on, as far as anyone has said.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.done > 0
            && self.before.is_some()
            && self.lies.is_none()
            && !self.aligned
            && self.found == [None; 2]
    }

    /// Takes over the progress, and what it rests on, of `other`.
    pub fn keep_progress(&mut self, other: &Self) {
        let mark = self.mark.take();
        *self = Self { mark, ..other.clone() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under_way(by_hand: [bool; 2]) -> Sections {
        Sections {
            boundaries: Some(vec![800.]),
            marks: Some(vec![[[0., 820.], [500., 820.]]]),
            by_hand,
            active: 1,
            done: 1,
            started: true,
            found: [Some([10., 20.]), None],
            ..Sections::default()
        }
    }

    #[test]
    fn a_new_sheet_keeps_what_was_set_by_hand_only() {
        let fixed = under_way([false; 2]).design();
        assert_eq!((fixed.boundaries, fixed.marks), (None, None));
        let chosen = under_way([true, false]).design();
        assert_eq!((chosen.boundaries, chosen.marks), (Some(vec![800.]), None));
        let design = under_way([true; 2]).design();
        assert!(design.boundaries.is_some() && design.marks.is_some());
        assert_eq!((design.active, design.done, design.started), (0, 0, false));
        // A division that no sheet has begun with is all by hand already.
        assert_eq!(design.design(), design);
    }
}
