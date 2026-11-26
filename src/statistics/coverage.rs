//! Bounds for recording gaps. A gap whose unobserved steps are known and tiny does not make a day or session partial; raw gap flags stay unchanged.
use super::*;

/// Most unobserved steps one gap may hide and still count as covered.
pub const GAP_STEPS: i64 = 100;

/// One ordered pad reading as the coverage check needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub(crate) utc: DateTime<Utc>,
    pub(crate) connection: String,
    /// Accounting quality was `observed` or `unchanged`.
    pub(crate) ordered: bool,
    /// Credited steps of this reading received walking time (or none were credited).
    pub(crate) timed: bool,
    pub(crate) steps: Option<u32>,
    pub(crate) elapsed: Option<u32>,
    /// The belt was confirmed stopped at or right after this reading: zero speed,
    /// or a Pause/Stop status before the next reading.
    pub(crate) stopped: bool,
}

/// Steps that a gap could have hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Gap {
    pub(crate) steps: i64,
}

/// `None` when `cur` continues `prev` without a gap; otherwise the gap's bound,
/// itself `None` when the step counters cannot bound it.
pub(crate) fn gap(prev: &Reading, cur: &Reading) -> Option<Option<Gap>> {
    let wall = (cur.utc - prev.utc).num_milliseconds();
    if cur.ordered && cur.timed && prev.connection == cur.connection && (0..=5000).contains(&wall) {
        return None;
    }
    let (Some(before), Some(after)) = (prev.steps, cur.steps) else {
        return Some(None);
    };
    let clock_reset = prev.elapsed.zip(cur.elapsed).is_some_and(|(a, b)| b < a);
    Some(if after < before || clock_reset {
        // The pad started a new workout (for example after being switched off).
        // After a confirmed stop only its new step counter is unobserved.
        prev.stopped.then_some(Gap {
            steps: after.into(),
        })
    } else {
        Some(Gap {
            steps: i64::from(after - before),
        })
    })
}

/// Every gap is bounded and hides at most `GAP_STEPS` steps.
pub(crate) fn tiny<'a>(gaps: impl IntoIterator<Item = &'a Option<Gap>>) -> bool {
    gaps.into_iter()
        .all(|g| g.is_some_and(|g| g.steps <= GAP_STEPS))
}
