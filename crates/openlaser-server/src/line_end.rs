// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a flying pass can pause without a seam: in the turn at the end of
//! its line, where the beam is off and the head is slow. The controller
//! reports the head's place about every 50 ms, in which an engraving moves
//! 25 mm and more, so a turn often falls between two reports. The compiled
//! pass knows every step it runs and when, so the next turn is worked out
//! ahead from where the head was last seen.

use crate::resume::RESTART_MATCH_MM;
use openlaser_compiler::cut::Piece;
use openlaser_compiler::program::Compiled;
use std::ops::Range;
use std::time::{Duration, Instant};

/// The part of the pass's top speed below which the head is in a turn.
const SLOW: f64 = 0.3;
/// How many reports the head's pace is taken from.
const REPORTS: usize = 4;

/// Whether the pass flies: an engraving or a flying cut.
pub(crate) fn flies(pass: &Compiled) -> bool {
    pass.pieces.iter().any(|piece| piece.process.joint && piece.process.run_up)
}

/// The steps of one flying pass, numbered through all its pieces.
#[derive(Clone, Debug)]
pub(crate) struct Steps {
    pieces: Vec<Piece>,
    /// The first step of each piece.
    starts: Vec<usize>,
    count: usize,
    /// The longest step, millimetres.
    longest: f64,
}

impl Steps {
    /// The steps of a pass with these pieces; none when they take unequal
    /// time or go nowhere.
    pub(crate) fn new(pieces: Vec<Piece>) -> Option<Self> {
        let interval = pieces.first()?.plan.interval;
        if interval <= 0. || pieces.iter().any(|p| (p.plan.interval - interval).abs() > 1e-9) {
            return None;
        }
        let mut starts = Vec::with_capacity(pieces.len());
        let mut count = 0;
        let mut longest: f64 = 0.;
        for piece in &pieces {
            starts.push(count);
            count += piece.plan.points.len().saturating_sub(1);
            longest =
                piece.plan.points.windows(2).map(|w| distance(w[0], w[1])).fold(longest, f64::max);
        }
        (count > 0 && longest > 0.).then_some(Self { pieces, starts, count, longest })
    }

    /// The step nearest to `place`, in job coordinates, of these.
    fn nearest(&self, place: [f64; 2], among: Range<usize>) -> Option<usize> {
        let (from, to) = (among.start, among.end.min(self.count));
        let mut best: Option<(f64, usize)> = None;
        for (piece, &start) in self.pieces.iter().zip(&self.starts) {
            let steps = piece.plan.points.len().saturating_sub(1);
            if start + steps <= from || start >= to {
                continue;
            }
            for i in from.saturating_sub(start)..steps.min(to - start) {
                let away = distance(piece.plan.points[i], place);
                if best.is_none_or(|(least, _)| away < least) {
                    best = Some((away, start + i));
                }
            }
        }
        best.filter(|(away, _)| *away < RESTART_MATCH_MM + self.longest).map(|(_, step)| step)
    }

    /// The first of these steps to pause at: in a turn with the beam off, or
    /// without a turn wherever it is off.
    fn pause(&self, among: Range<usize>) -> Option<usize> {
        let (from, to) = (among.start, among.end.min(self.count));
        let mut off = None;
        for (piece, &start) in self.pieces.iter().zip(&self.starts) {
            let steps = piece.plan.points.len().saturating_sub(1);
            if !piece.process.run_up || start + steps <= from {
                continue;
            }
            if start >= to {
                break;
            }
            for i in from.saturating_sub(start)..steps.min(to - start) {
                off = off.or(Some(start + i));
                let step = distance(piece.plan.points[i], piece.plan.points[i + 1]);
                if step <= self.longest * SLOW {
                    return Some(start + i);
                }
            }
        }
        off
    }
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Follows a flying pass through the reports of the head's place and says
/// when it gets to where it can pause.
#[derive(Debug)]
pub(crate) struct Follow {
    /// Which pass it follows.
    pub(crate) pass: usize,
    steps: Steps,
    /// The last reports that agree on one pace, the oldest first.
    seen: Vec<(usize, Instant)>,
}

impl Follow {
    pub(crate) fn new(pass: usize, steps: Steps) -> Self {
        Self { pass, steps, seen: Vec::new() }
    }

    /// The steps a second the reports agree on.
    fn pace(&self) -> Option<f64> {
        let (&(first, since), &(last, at)) = (self.seen.first()?, self.seen.last()?);
        let seconds = at.saturating_duration_since(since).as_secs_f64();
        (last > first && seconds > 0.).then(|| float(last - first) / seconds)
    }

    /// Takes the head's place, in job coordinates, as reported at `at`: when
    /// to pause, before `deadline`. None until three reports in a row agree
    /// on the head's pace, so neither a late report nor a neighbouring line
    /// can put the pause into the marks.
    pub(crate) fn report(
        &mut self,
        place: [f64; 2],
        at: Instant,
        deadline: Instant,
    ) -> Option<Instant> {
        let expected = self.pace().zip(self.seen.last().copied()).map(|(pace, (step, since))| {
            let passed = at.saturating_duration_since(since).as_secs_f64();
            (step + whole(pace * passed), whole(pace * (0.01 + passed * 0.2)))
        });
        let near = expected.and_then(|(step, off)| {
            self.steps.nearest(place, step.saturating_sub(off)..step + off + 1)
        });
        let Some(step) = near else {
            // The first reports, or one that does not fit them: from here on.
            let step = self.steps.nearest(place, 0..self.steps.count);
            let follows = |&(before, _): &(usize, Instant)| step.is_some_and(|s| s > before);
            if expected.is_some() || !self.seen.last().is_some_and(follows) {
                self.seen.clear();
            }
            self.seen.extend(step.map(|step| (step, at)));
            return None;
        };
        self.seen.push((step, at));
        if self.seen.len() > REPORTS {
            self.seen.remove(0);
        }
        let speed = self.pace()?;
        // What the head has done since the report counts too.
        let now = Instant::now().max(at);
        let here = step + whole(speed * now.saturating_duration_since(at).as_secs_f64());
        let left = deadline.saturating_duration_since(now).as_secs_f64();
        let pause = self.steps.pause(here..here + whole(speed * left))?;
        Some(now + Duration::from_secs_f64(float(pause - here) / speed))
    }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "never negative")]
fn whole(steps: f64) -> usize {
    steps.max(0.).round() as usize
}

#[expect(clippy::cast_precision_loss, reason = "far fewer steps than 2^52")]
fn float(steps: usize) -> f64 {
    steps as f64
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_precision_loss, reason = "known test path")]
mod tests {
    use super::{Follow, Piece, Steps};
    use openlaser_compiler::motion::{Plan, Sample};
    use openlaser_core::toolpath::SegmentProcess;
    use std::time::{Duration, Instant};

    /// Steps of a millisecond along the line at height `y`, by these lengths.
    fn piece(from: f64, y: f64, steps: &[f64], off: bool) -> Piece {
        let mut points = vec![[from, y]];
        let mut distances = vec![0.];
        for step in steps {
            let last = points[points.len() - 1][0];
            points.push([last + step, y]);
            distances.push(distances[distances.len() - 1] + step.abs());
        }
        let sample = Sample { analog: 0, power: 0, frequency: 0, tail: 0 };
        Piece {
            plan: Plan { interval: 1e-3, distances: distances.into(), points: points.into() },
            samples: vec![sample; steps.len()].into(),
            process: SegmentProcess { joint: off, run_up: off, ..SegmentProcess::default() },
        }
    }

    /// Two lines at 500 mm/s: 100 steps of marks, a white gap of 20, 100 of
    /// marks, the turn of 100 steps from full speed to rest and back, and
    /// the next line the other way.
    fn lines() -> Steps {
        let brake: Vec<f64> = (0..50).map(|i| 0.5 - f64::from(i) * 0.01).collect();
        let back: Vec<f64> = brake.iter().rev().map(|s| -s).collect();
        let end = 110. + brake.iter().sum::<f64>();
        Steps::new(vec![
            piece(0., 0., &[0.5; 100], false),
            piece(50., 0., &[0.5; 20], true),
            piece(60., 0., &[0.5; 100], false),
            piece(110., 0., &brake, true),
            piece(end, 0.1, &back, true),
            piece(110., 0.1, &[-0.5; 200], false),
        ])
        .unwrap()
    }

    #[test]
    fn the_pause_waits_for_the_turn_and_not_for_a_white_gap() {
        let steps = lines();
        // Slower than a third of 0.5 mm a step, 36 steps into the run-out.
        assert_eq!(steps.pause(30..5000), Some(256));
        // Already in the turn: at once. Past it: no other within the time.
        assert_eq!(steps.pause(270..5000), Some(270));
        assert_eq!(steps.pause(400..5000), None);
        // Without the time to reach the turn the gap has to do.
        assert_eq!(steps.pause(30..180), Some(100));
    }

    #[test]
    fn a_place_off_the_path_has_no_step() {
        let steps = lines();
        assert_eq!(steps.nearest([25., 0.], 0..520), Some(50));
        assert_eq!(steps.nearest([25., 0.01], 40..80), Some(50));
        assert_eq!(steps.nearest([25., 3.], 0..520), None);
    }

    #[test]
    fn reports_that_agree_give_the_turn_between_them() {
        let mut follow = Follow::new(0, lines());
        // In the future, so the time the test itself takes does not count.
        let start = Instant::now() + Duration::from_mins(1);
        let at = |ms| start + Duration::from_millis(ms);
        let deadline = at(8000);
        assert_eq!(follow.report([5., 0.], at(10), deadline), None);
        assert_eq!(follow.report([30., 0.], at(60), deadline), None);
        // The third 50 ms and 25 mm on: the turn is slow 256 steps in.
        let due = follow.report([55., 0.], at(110), deadline).unwrap();
        let off = due.max(at(256)).duration_since(due.min(at(256)));
        assert!(off < Duration::from_micros(10), "{off:?}");
        // One that is 40 ms late says nothing, nor the one after it.
        assert_eq!(follow.report([80., 0.], at(200), deadline), None);
        assert_eq!(follow.report([105., 0.], at(210), deadline), None);
    }

    #[test]
    fn a_machine_that_runs_at_another_pace_is_followed_too() {
        let mut follow = Follow::new(0, lines());
        let start = Instant::now() + Duration::from_mins(1);
        let at = |ms| start + Duration::from_millis(ms);
        // Half as fast as compiled.
        assert_eq!(follow.report([5., 0.], at(20), at(8000)), None);
        assert_eq!(follow.report([30., 0.], at(120), at(8000)), None);
        let due = follow.report([55., 0.], at(220), at(8000)).unwrap();
        let off = due.max(at(512)).duration_since(due.min(at(512)));
        assert!(off < Duration::from_micros(10), "{off:?}");
    }
}
