// SPDX-License-Identifier: GPL-3.0-or-later

//! The cutting order.

use crate::{Error, Result, feature};
use openlaser_core::features::{CutOrder, OrderStrategy};
use openlaser_core::geometry::Point;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The most contours nearest-next ordering takes. Each step searches every
/// contour left, some 0.7 s at this size on a current desktop.
const MAX_NEAREST: usize = 10_000;

/// The most contours heat spreading takes: a cheaper search than
/// nearest-next, some 0.7 s at a full sheet.
const MAX_SPREAD: usize = crate::MAX_CONTOURS;

/// What ordering needs to know about one prepared contour.
pub(crate) struct Item {
    /// The middle of its extent.
    pub center: Point,
    /// Whether it is a plain circle.
    pub circle: bool,
    /// How many contours lie around it.
    pub level: usize,
    /// Those of them that wait for it, by index.
    pub around: Vec<usize>,
    /// The drawing contours it came from.
    pub sources: Vec<usize>,
}

/// The indices of `items` in cutting order.
pub(crate) fn arrange(items: &[Item], order: &CutOrder) -> Result<Vec<usize>> {
    let mut sequence = base_order(items, &order.strategy)?;
    if order.circles_first {
        sequence.sort_by_key(|&i| !items[i].circle);
    }
    if order.inside_first() {
        sequence.sort_by_key(|&i| Reverse(items[i].level));
    }
    if order.spread_heat {
        sequence = spread(items, order, sequence)?;
    }
    Ok(sequence)
}

/// `sequence`, which goes through one `layer` after another, with every
/// contour held back until all that lies inside it is cut. A layer runs on
/// as far as it can, so the head changes its settings as seldom as
/// possible. A sequence that already fits stays as it is.
pub(crate) fn inside_first(
    items: &[Item],
    sequence: &[usize],
    layer: impl Fn(usize) -> usize,
) -> Vec<usize> {
    let mut waiting = vec![0usize; items.len()];
    for &i in sequence {
        for &outer in &items[i].around {
            waiting[outer] += 1;
        }
    }
    let mut place = vec![0; items.len()];
    for (at, &i) in sequence.iter().enumerate() {
        place[i] = at;
    }
    let mut ready: BTreeSet<(usize, usize)> =
        sequence.iter().filter(|&&i| waiting[i] == 0).map(|&i| (layer(i), place[i])).collect();
    let mut current = sequence.first().map_or(0, |&i| layer(i));
    let mut arranged = Vec::with_capacity(sequence.len());
    while let Some(next) = {
        let here = ready.range((current, 0)..=(current, usize::MAX)).next();
        here.or_else(|| ready.first()).copied()
    } {
        ready.remove(&next);
        current = next.0;
        let i = sequence[next.1];
        arranged.push(i);
        for &outer in &items[i].around {
            waiting[outer] -= 1;
            if waiting[outer] == 0 {
                ready.insert((layer(outer), place[outer]));
            }
        }
    }
    arranged
}

/// Whether `sequence` cuts a contour before something that lies inside it.
pub(crate) fn outside_early(items: &[Item], sequence: &[usize]) -> bool {
    let mut cut = vec![false; items.len()];
    sequence.iter().any(|&i| {
        cut[i] = true;
        items[i].around.iter().any(|&outer| cut[outer])
    })
}

fn base_order(items: &[Item], strategy: &OrderStrategy) -> Result<Vec<usize>> {
    let mut sequence: Vec<usize> = (0..items.len()).collect();
    let by = |key: fn(&Point) -> f64, descending: bool| {
        move |a: &usize, b: &usize| {
            let (a, b) = (key(&items[*a].center), key(&items[*b].center));
            if descending { b.total_cmp(&a) } else { a.total_cmp(&b) }
        }
    };
    match strategy {
        OrderStrategy::AsDrawn => {}
        OrderStrategy::LeftToRight => sequence.sort_by(by(|p| p.x, false)),
        OrderStrategy::RightToLeft => sequence.sort_by(by(|p| p.x, true)),
        OrderStrategy::BottomToTop => sequence.sort_by(by(|p| p.y, false)),
        OrderStrategy::TopToBottom => sequence.sort_by(by(|p| p.y, true)),
        OrderStrategy::Nearest => sequence = nearest(items)?,
        OrderStrategy::Manual(listed) => {
            let ranks = manual_ranks(items, listed)?;
            sequence.sort_by_key(|&i| {
                items[i].sources.iter().filter_map(|s| ranks.get(s)).min().copied()
            });
        }
    }
    Ok(sequence)
}

/// Each next contour the nearest to the last, starting from the origin.
fn nearest(items: &[Item]) -> Result<Vec<usize>> {
    if items.len() > MAX_NEAREST {
        return Err(Error::Limit(format!(
            "nearest-next ordering takes up to {MAX_NEAREST} contours; choose a positional order"
        )));
    }
    let mut pending: Vec<usize> = (0..items.len()).collect();
    let mut sequence = Vec::with_capacity(items.len());
    let mut at = Point::ORIGIN;
    while !pending.is_empty() {
        let (slot, &index) = pending
            .iter()
            .enumerate()
            .min_by(|a, b| {
                at.distance(items[*a.1].center).total_cmp(&at.distance(items[*b.1].center))
            })
            .unwrap_or((0, &pending[0]));
        sequence.push(index);
        at = items[index].center;
        pending.remove(slot);
    }
    Ok(sequence)
}

/// The rank of every drawing contour in a manual order, which must list
/// each exactly once.
fn manual_ranks(items: &[Item], listed: &[usize]) -> Result<BTreeMap<usize, usize>> {
    let mut sorted = listed.to_vec();
    sorted.sort_unstable();
    let mut sources: Vec<usize> =
        items.iter().flat_map(|item| item.sources.iter().copied()).collect();
    sources.sort_unstable();
    sources.dedup();
    if sorted != sources {
        return Err(feature(
            "order",
            "a manual order must list every drawing contour exactly once",
        ));
    }
    Ok(listed.iter().enumerate().map(|(rank, index)| (*index, rank)).collect())
}

/// Keeps consecutive cuts apart: within each run of equal priority, the
/// next contour is the one farthest from the last.
fn spread(items: &[Item], order: &CutOrder, mut pending: Vec<usize>) -> Result<Vec<usize>> {
    if pending.len() > MAX_SPREAD {
        return Err(Error::Limit(format!(
            "spreading heat takes up to {MAX_SPREAD} contours; turn it off for this sheet"
        )));
    }
    let priority = |i: usize| {
        let level = if order.inside_first() { items[i].level } else { 0 };
        (level, order.circles_first && items[i].circle)
    };
    let mut sequence = Vec::with_capacity(pending.len());
    let mut previous: Option<usize> = None;
    while !pending.is_empty() {
        let group = priority(pending[0]);
        let mut chosen = 0;
        if let Some(last) = previous {
            let mut farthest = items[last].center.distance(items[pending[0]].center);
            for (slot, &candidate) in pending.iter().enumerate().skip(1) {
                if priority(candidate) != group {
                    continue;
                }
                let distance = items[last].center.distance(items[candidate].center);
                if distance > farthest {
                    farthest = distance;
                    chosen = slot;
                }
            }
        }
        let index = pending.remove(chosen);
        sequence.push(index);
        previous = Some(index);
    }
    Ok(sequence)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(center: [f64; 2], circle: bool, around: &[usize], source: usize) -> Item {
        Item {
            center: Point::from(center),
            circle,
            level: around.len(),
            around: around.to_vec(),
            sources: vec![source],
        }
    }

    fn items() -> Vec<Item> {
        // An outline at the origin with a round hole and a square hole, and
        // a second part to the right.
        vec![
            item([50., 50.], false, &[], 0),
            item([30., 50.], true, &[0], 1),
            item([70., 50.], false, &[0], 2),
            item([150., 50.], false, &[], 3),
        ]
    }

    /// Positional strategies sort by the centre and nearest-next walks from
    /// the origin. What lies inside always comes before what is around it,
    /// and circles before the rest, both as stable sorts.
    #[test]
    fn strategies_and_priorities_compose() {
        // Files from before the inside always came first may say it does not.
        for inner_first in [false, true] {
            let order = |strategy, circles_first| CutOrder {
                strategy,
                inner_first,
                circles_first,
                spread_heat: false,
            };
            let arranged = |strategy, circles_first| {
                arrange(&items(), &order(strategy, circles_first)).unwrap()
            };
            assert_eq!(arranged(OrderStrategy::AsDrawn, false), vec![1, 2, 0, 3]);
            assert_eq!(arranged(OrderStrategy::RightToLeft, false), vec![2, 1, 3, 0]);
            assert_eq!(arranged(OrderStrategy::Nearest, false), vec![1, 2, 0, 3]);
            assert_eq!(arranged(OrderStrategy::LeftToRight, true), vec![1, 2, 0, 3]);
            assert_eq!(arranged(OrderStrategy::RightToLeft, true), vec![1, 2, 3, 0]);
        }
    }

    /// Where the layers' order puts an outline before what lies inside it,
    /// the outline waits, and each layer still runs in as few stretches as
    /// it can.
    #[test]
    fn an_outline_waits_for_everything_inside_it() {
        let mut items = items();
        // A letter in the square hole.
        items.push(item([70., 50.], false, &[0, 2], 4));
        let one = |_| 0;
        assert_eq!(inside_first(&items, &[1, 4, 2, 0, 3], one), vec![1, 4, 2, 0, 3]);
        assert_eq!(inside_first(&items, &[3, 0, 1, 2, 4], one), vec![3, 1, 4, 2, 0]);
        // Outlines on the first layer, holes on the second.
        let holes = |i| usize::from([1, 2].contains(&i));
        assert_eq!(inside_first(&items, &[4, 0, 3, 1, 2], holes), vec![4, 3, 1, 2, 0]);
        // Two parts, whose outlines are on one layer and holes on another.
        let parts = vec![
            item([0., 0.], false, &[], 0),
            item([50., 0.], false, &[], 1),
            item([0., 0.], true, &[0], 2),
            item([50., 0.], true, &[1], 3),
        ];
        assert_eq!(inside_first(&parts, &[0, 1, 2, 3], |i| i / 2), vec![2, 3, 0, 1]);
    }

    /// A manual order lists drawing contours, and must list all of them
    /// exactly once; spreading heat alternates between far-apart contours
    /// within each priority group.
    #[test]
    fn manual_and_heat_spreading_orders() {
        let manual =
            CutOrder { strategy: OrderStrategy::Manual(vec![3, 0, 2, 1]), ..CutOrder::default() };
        let picked = arrange(&items(), &manual).unwrap();
        assert_eq!(picked, vec![3, 0, 2, 1]);
        assert!(outside_early(&items(), &picked));
        let safe = arrange(&items(), &CutOrder { inner_first: true, ..manual }).unwrap();
        assert_eq!(safe, vec![2, 1, 3, 0]);
        assert!(!outside_early(&items(), &safe));
        let short = CutOrder { strategy: OrderStrategy::Manual(vec![3, 2]), ..CutOrder::default() };
        assert!(matches!(arrange(&items(), &short), Err(Error::Feature { .. })));
        let heat = CutOrder {
            strategy: OrderStrategy::AsDrawn,
            inner_first: true,
            circles_first: false,
            spread_heat: true,
        };
        assert_eq!(arrange(&items(), &heat).unwrap(), vec![1, 2, 3, 0]);
    }
}
