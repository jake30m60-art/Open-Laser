// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing a drawing back out as a plain DXF: every line a LINE, every arc
//! an ARC and every full circle a CIRCLE, on the contour's layer, in
//! millimetres. R12 entities only, so any CAD program and cutter reads it.

use openlaser_core::geometry::{Curve, Drawing};
use std::f64::consts::TAU;
use std::fmt::Write as _;

/// A sweep this close to a full turn is a circle.
const FULL: f64 = 1e-9;

/// The drawing as DXF text, with CRLF line ends.
#[must_use]
pub fn write(drawing: &Drawing) -> String {
    let mut out = String::new();
    let mut pair = |code: u16, value: &str| {
        let _ = write!(out, "{code:>3}\r\n{value}\r\n");
    };
    pair(0, "SECTION");
    pair(2, "HEADER");
    pair(9, "$ACADVER");
    pair(1, "AC1009");
    pair(9, "$INSUNITS");
    pair(70, "4");
    pair(0, "ENDSEC");
    pair(0, "SECTION");
    pair(2, "ENTITIES");
    for contour in &drawing.contours {
        let layer = layer_name(&contour.layer);
        for curve in &contour.curves {
            match *curve {
                Curve::Line { start, end } => {
                    pair(0, "LINE");
                    pair(8, &layer);
                    pair(10, &number(start.x));
                    pair(20, &number(start.y));
                    pair(11, &number(end.x));
                    pair(21, &number(end.y));
                }
                Curve::Arc { center, radius, start_angle, sweep } => {
                    let full = sweep.abs() >= TAU - FULL;
                    pair(0, if full { "CIRCLE" } else { "ARC" });
                    pair(8, &layer);
                    pair(10, &number(center.x));
                    pair(20, &number(center.y));
                    pair(40, &number(radius));
                    if !full {
                        // A DXF arc runs counterclockwise from its start.
                        let (from, to) = if sweep >= 0. {
                            (start_angle, start_angle + sweep)
                        } else {
                            (start_angle + sweep, start_angle)
                        };
                        pair(50, &number(from.to_degrees().rem_euclid(360.)));
                        pair(51, &number(to.to_degrees().rem_euclid(360.)));
                    }
                }
            }
        }
    }
    pair(0, "ENDSEC");
    pair(0, "EOF");
    out
}

/// A layer name DXF accepts: no line breaks, never empty.
fn layer_name(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if name.trim().is_empty() { "0".to_owned() } else { name }
}

/// A coordinate to the micrometre and finer, without a trailing tail.
fn number(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openlaser_core::geometry::{Contour, Point};

    /// Lines, a clockwise and a counterclockwise arc and a circle come back
    /// as the same geometry, on their layers.
    #[test]
    fn a_written_drawing_reads_back_the_same() {
        let p = |x, y| Point::new(x, y);
        let drawing = Drawing {
            contours: vec![
                Contour {
                    layer: "Schnitt".into(),
                    curves: vec![
                        Curve::Line { start: p(0., 0.), end: p(10., 0.) },
                        Curve::Arc {
                            center: p(10., 5.),
                            radius: 5.,
                            start_angle: -TAU / 4.,
                            sweep: TAU / 2.,
                        },
                        Curve::Line { start: p(10., 10.), end: p(0., 10.) },
                        Curve::Arc {
                            center: p(0., 5.),
                            radius: 5.,
                            start_angle: TAU / 4.,
                            sweep: TAU / 2.,
                        },
                    ],
                },
                Contour { layer: "Loch".into(), curves: vec![Curve::circle(p(5., 5.), 1.5)] },
                Contour {
                    layer: "Bogen".into(),
                    curves: vec![Curve::Arc {
                        center: p(30., 0.),
                        radius: 4.,
                        start_angle: 0.,
                        sweep: -TAU / 4.,
                    }],
                },
            ],
        };
        let text = write(&drawing);
        assert!(text.contains("CIRCLE") && text.ends_with("EOF\r\n"));
        let back = crate::import(text.as_bytes()).unwrap();
        assert_eq!(back.units, crate::Units::Millimeters);
        let length = |d: &Drawing, layer: &str| -> f64 {
            d.contours
                .iter()
                .filter(|c| c.layer == layer)
                .flat_map(|c| &c.curves)
                .map(Curve::length)
                .sum()
        };
        for layer in ["Schnitt", "Loch", "Bogen"] {
            let (a, b) = (length(&drawing, layer), length(&back.drawing, layer));
            assert!((a - b).abs() < 1e-5, "{layer}: {a} vs {b}");
        }
        assert_eq!(back.drawing.contours.iter().filter(|c| c.layer == "Schnitt").count(), 1);
        let arcs = back
            .drawing
            .contours
            .iter()
            .flat_map(|c| &c.curves)
            .filter(|c| matches!(c, Curve::Arc { .. }))
            .count();
        assert_eq!(arcs, 4, "arcs stay arcs");
    }

    #[test]
    fn numbers_and_layers_are_tidy() {
        assert_eq!(number(1.5), "1.5");
        assert_eq!(number(-0.000_000_1), "0");
        assert_eq!(number(10.), "10");
        assert_eq!(layer_name("a\nb"), "a b");
        assert_eq!(layer_name(""), "0");
    }
}
