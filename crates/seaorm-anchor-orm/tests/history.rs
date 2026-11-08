//! The interval rules, tested without a database: examples and properties.
use chrono::{DateTime, Duration, TimeZone, Utc};
use proptest::prelude::*;
use seaorm_anchor_orm::history::*;

fn t(day: i64) -> Instant {
    Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap() + Duration::days(day)
}

fn iv(from: i64, to: Option<i64>, v: char) -> Interval<char> {
    Interval {
        from: t(from),
        to: to.map(t),
        value: v,
    }
}

fn set(h: &[Interval<char>], at: i64, v: Option<char>) -> Vec<Interval<char>> {
    apply(h, &plan_set(h, t(at), v.as_ref()))
}

#[test]
fn first_write_opens_an_interval() {
    assert_eq!(set(&[], 5, Some('a')), [iv(5, None, 'a')]);
}

#[test]
fn a_change_closes_the_open_interval_and_opens_a_new_one() {
    let h = [iv(1, None, 'a')];
    assert_eq!(
        set(&h, 10, Some('b')),
        [iv(1, Some(10), 'a'), iv(10, None, 'b')]
    );
}

#[test]
fn the_same_value_is_a_noop() {
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    assert!(plan_set(&h, t(4), Some(&'a')).is_empty());
    assert!(plan_set(&h, t(10), Some(&'b')).is_empty());
    assert!(plan_set(&h, t(99), Some(&'b')).is_empty());
}

#[test]
fn backdating_inside_an_interval_splits_it_and_ends_at_the_next_start() {
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    assert_eq!(
        set(&h, 4, Some('c')),
        [iv(1, Some(4), 'a'), iv(4, Some(10), 'c'), iv(10, None, 'b')]
    );
}

#[test]
fn backdating_before_the_first_interval_ends_where_it_starts() {
    let h = [iv(10, None, 'b')];
    assert_eq!(
        set(&h, 3, Some('a')),
        [iv(3, Some(10), 'a'), iv(10, None, 'b')]
    );
}

#[test]
fn writing_at_an_interval_start_replaces_it() {
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    assert_eq!(
        set(&h, 10, Some('c')),
        [iv(1, Some(10), 'a'), iv(10, None, 'c')]
    );
    assert_eq!(
        set(&h, 1, Some('c')),
        [iv(1, Some(10), 'c'), iv(10, None, 'b')]
    );
}

#[test]
fn equal_neighbours_are_merged() {
    // Backdating b into a's interval, next to b: one interval from the earlier start.
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    assert_eq!(
        set(&h, 4, Some('b')),
        [iv(1, Some(4), 'a'), iv(4, None, 'b')]
    );
    // Replacing the start of b with a: a absorbs it.
    assert_eq!(set(&h, 10, Some('a')), [iv(1, None, 'a')]);
    // Rewriting the middle one to match both neighbours collapses all three.
    let h = [iv(1, Some(4), 'a'), iv(4, Some(10), 'b'), iv(10, None, 'a')];
    assert_eq!(set(&h, 4, Some('a')), [iv(1, None, 'a')]);
}

#[test]
fn a_write_after_a_gap_extends_to_the_next_interval() {
    let h = [iv(1, Some(3), 'a'), iv(10, None, 'c')];
    assert_eq!(
        set(&h, 5, Some('b')),
        [iv(1, Some(3), 'a'), iv(5, Some(10), 'b'), iv(10, None, 'c')]
    );
    // A value written exactly where another ended merges with it if equal.
    assert_eq!(
        set(&h, 3, Some('a')),
        [iv(1, Some(10), 'a'), iv(10, None, 'c')]
    );
}

#[test]
fn clearing_ends_the_interval_and_leaves_a_gap() {
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    assert_eq!(set(&h, 10, None), [iv(1, Some(10), 'a')]);
    assert_eq!(
        set(&h, 12, None),
        [iv(1, Some(10), 'a'), iv(10, Some(12), 'b')]
    );
    assert_eq!(set(&h, 4, None), [iv(1, Some(4), 'a'), iv(10, None, 'b')]);
    assert!(
        plan_set(&h, t(0), None).is_empty(),
        "nothing holds before the first interval"
    );
    assert!(plan_set(&[iv(1, Some(2), 'a')], t(5), None).is_empty());
}

#[test]
fn operations_come_in_a_safe_order() {
    // Merging forward deletes the next interval before the previous one grows over it.
    let h = [iv(1, Some(10), 'a'), iv(10, None, 'b')];
    let ops = plan_set(&h, t(10), Some(&'a'));
    assert!(matches!(ops[0], Op::Delete { .. }), "{ops:?}");
    assert!(matches!(ops[1], Op::SetEnd { .. }), "{ops:?}");
}

// ---- Properties ----

fn arb_write() -> impl Strategy<Value = (i64, Option<char>)> {
    (
        0i64..40,
        prop_oneof![3 => (0u8..3).prop_map(|n| Some((b'a' + n) as char)), 1 => Just(None)],
    )
}

fn probes() -> Vec<DateTime<Utc>> {
    (-2..44).map(t).collect()
}

proptest! {
    /// After any sequence of writes the history is valid, has no redundant neighbours, and
    /// every single operation leaves the table valid (the database checks after each one).
    #[test]
    fn any_sequence_of_writes_keeps_history_valid(writes in prop::collection::vec(arb_write(), 0..40)) {
        let mut h: Vec<Interval<char>> = Vec::new();
        for (day, v) in writes {
            let ops = plan_set(&h, t(day), v.as_ref());
            let mut stepwise = h.clone();
            for op in &ops {
                stepwise = apply(&stepwise, std::slice::from_ref(op));
                // Two intervals may only touch, never overlap, after each statement.
                prop_assert!(check(&stepwise).is_ok(), "{op:?} on {h:?}: {:?}", check(&stepwise));
            }
            h = apply(&h, &ops);
            prop_assert_eq!(&h, &stepwise);
            prop_assert!(check(&h).is_ok(), "{:?}", check(&h));
            prop_assert!(!has_redundant_neighbours(&h), "{h:?}");
            prop_assert!(h.iter().filter(|i| i.to.is_none()).count() <= 1);
        }
    }

    /// The write takes effect at its instant, history before it is untouched, and so is
    /// everything from where the next interval began.
    #[test]
    fn a_write_changes_only_its_own_stretch(
        writes in prop::collection::vec(arb_write(), 0..30),
        (day, v) in arb_write(),
    ) {
        let mut h: Vec<Interval<char>> = Vec::new();
        for (d, w) in writes {
            h = set(&h, d, w);
        }
        let next_start = h.iter().filter(|i| i.from > t(day)).map(|i| i.from).min();
        let after = set(&h, day, v);
        prop_assert_eq!(value_at(&after, t(day)).copied(), v);
        for x in probes() {
            let untouched = x < t(day) || next_start.is_some_and(|n| x >= n);
            if untouched {
                // Merging can only extend an interval, never change what holds at x.
                prop_assert_eq!(value_at(&after, x), value_at(&h, x), "at day {}", (x - t(0)).num_days());
            }
        }
    }

    /// Writing the same thing twice is the same as writing it once.
    #[test]
    fn writes_are_idempotent(writes in prop::collection::vec(arb_write(), 0..30), (day, v) in arb_write()) {
        let mut h: Vec<Interval<char>> = Vec::new();
        for (d, w) in writes {
            h = set(&h, d, w);
        }
        let once = set(&h, day, v);
        prop_assert!(plan_set(&once, t(day), v.as_ref()).is_empty());
    }

    /// Setting a value for every day in order gives one interval per run of equal values.
    #[test]
    fn in_order_writes_match_the_obvious_timeline(values in prop::collection::vec(0u8..3, 1..30)) {
        let mut h: Vec<Interval<char>> = Vec::new();
        for (day, n) in values.iter().enumerate() {
            h = set(&h, i64::try_from(day).unwrap(), Some((b'a' + n) as char));
        }
        let runs = values.windows(2).filter(|w| w[0] != w[1]).count() + 1;
        prop_assert_eq!(h.len(), runs);
        prop_assert!(h.last().unwrap().to.is_none());
    }
}
