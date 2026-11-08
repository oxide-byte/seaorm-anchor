//! The interval rules for historized values, as pure functions.
//!
//! A historized field keeps a list of [`Interval`]s per instance, half-open `[from, to)`,
//! with `to == None` for the open one. [`plan_set`] turns "this value from this instant" into
//! the table operations that keep the list valid, and [`apply`] runs them on a list so the
//! rules can be tested without a database.
//!
//! The rules (ADR 0012):
//!
//! 1. A value holds from its start until the next change. Writing `v` at `t` closes the
//!    interval that covers `t` at `t` (or replaces it if it starts at `t`), and the new
//!    interval ends where the next existing one starts, or stays open.
//! 2. Writing the value that already holds at `t` changes nothing.
//! 3. Neighbouring intervals with equal values are merged, so history never records a
//!    change that is not one.
//! 4. Clearing at `t` ends the covering interval at `t` and leaves a gap until the next one.
//!    Clearing where nothing holds changes nothing.
//! 5. The result never has overlaps, empty intervals or more than one open interval.
//!
//! Operations come out in an order that keeps the table valid after each statement: deletes,
//! then intervals that shrink, then ones that grow, then inserts.
use chrono::{DateTime, Utc};

/// A point in time. Postgres keeps microseconds, see [`to_micros`].
pub type Instant = DateTime<Utc>;

/// Truncate to microseconds, the precision of `timestamptz`, so values compare equal after a
/// round trip through the database.
pub fn to_micros(t: Instant) -> Instant {
    DateTime::from_timestamp_micros(t.timestamp_micros()).expect("a valid timestamp")
}

/// A value and the half-open interval `[from, to)` it holds in. `to == None` is open-ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interval<V> {
    /// First instant the value holds.
    pub from: Instant,
    /// First instant it no longer holds, or `None` if it still does.
    pub to: Option<Instant>,
    /// The value.
    pub value: V,
}

impl<V> Interval<V> {
    /// Whether `t` is inside the interval.
    pub fn contains(&self, t: Instant) -> bool {
        self.from <= t && self.to.is_none_or(|end| t < end)
    }
}

/// One table operation. Intervals of one instance are identified by their `from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op<V> {
    /// Remove the interval that starts at `from`.
    Delete {
        /// Start of the interval.
        from: Instant,
    },
    /// Change the end of the interval that starts at `from`.
    SetEnd {
        /// Start of the interval.
        from: Instant,
        /// New end, `None` for open.
        to: Option<Instant>,
    },
    /// Add an interval.
    Insert(Interval<V>),
}

/// The value that holds at `t`.
pub fn value_at<V>(history: &[Interval<V>], t: Instant) -> Option<&V> {
    history.iter().find(|i| i.contains(t)).map(|i| &i.value)
}

/// Plan the operations for setting `value` from `at` (`None` clears). See the module rules.
pub fn plan_set<V: Clone + PartialEq>(
    history: &[Interval<V>],
    at: Instant,
    value: Option<&V>,
) -> Vec<Op<V>> {
    let covering = history.iter().find(|i| i.contains(at));
    match (covering, value) {
        (Some(c), Some(v)) if &c.value == v => return Vec::new(),
        (None, None) => return Vec::new(),
        _ => {}
    }

    let (mut deletes, mut shrinks, mut grows, mut inserts) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if let Some(c) = covering {
        if c.from == at {
            deletes.push(Op::Delete { from: c.from });
        } else {
            shrinks.push(Op::SetEnd {
                from: c.from,
                to: Some(at),
            });
        }
    }

    if let Some(v) = value {
        let next = history
            .iter()
            .filter(|i| i.from > at)
            .min_by_key(|i| i.from);
        let mut end = next.map(|n| n.from);
        if let Some(n) = next.filter(|n| &n.value == v) {
            deletes.push(Op::Delete { from: n.from });
            end = n.to;
        }
        let previous = history.iter().find(|i| i.to == Some(at));
        match previous.filter(|p| &p.value == v) {
            Some(p) => grows.push(Op::SetEnd {
                from: p.from,
                to: end,
            }),
            None => inserts.push(Op::Insert(Interval {
                from: at,
                to: end,
                value: v.clone(),
            })),
        }
    }

    [deletes, shrinks, grows, inserts].concat()
}

/// Run operations on a history, one after the other, and return it sorted by start.
pub fn apply<V: Clone>(history: &[Interval<V>], ops: &[Op<V>]) -> Vec<Interval<V>> {
    let mut h = history.to_vec();
    for op in ops {
        match op {
            Op::Delete { from } => h.retain(|i| i.from != *from),
            Op::SetEnd { from, to } => {
                if let Some(i) = h.iter_mut().find(|i| i.from == *from) {
                    i.to = *to;
                }
            }
            Op::Insert(i) => h.push(i.clone()),
        }
    }
    h.sort_by_key(|i| i.from);
    h
}

/// Check that a history is valid: sorted, no empty interval, no overlap, at most one open
/// interval and it is the last. Returns the first problem found.
pub fn check<V>(history: &[Interval<V>]) -> Result<(), String> {
    let mut sorted: Vec<&Interval<V>> = history.iter().collect();
    sorted.sort_by_key(|i| i.from);
    for (n, i) in sorted.iter().enumerate() {
        if i.to.is_some_and(|end| end <= i.from) {
            return Err(format!("empty interval starting at {}", i.from));
        }
        if let Some(next) = sorted.get(n + 1) {
            match i.to {
                None => return Err(format!("open interval at {} is not last", i.from)),
                Some(end) if end > next.from => {
                    return Err(format!(
                        "{} overlaps the one starting at {}",
                        i.from, next.from
                    ));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

/// Whether two neighbouring intervals touch and hold equal values, which rule 3 forbids.
pub fn has_redundant_neighbours<V: PartialEq>(history: &[Interval<V>]) -> bool {
    let mut sorted: Vec<&Interval<V>> = history.iter().collect();
    sorted.sort_by_key(|i| i.from);
    sorted
        .windows(2)
        .any(|w| w[0].to == Some(w[1].from) && w[0].value == w[1].value)
}
