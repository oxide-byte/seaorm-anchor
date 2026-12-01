//! Time travel over whole queries: `as_of`, `history` and `changed_between`.
//!
//! [`Select::as_of`] reads the state at one instant. [`Select::history`] reconstructs the
//! logical states of an instance over time by merging the intervals of its fields, and
//! [`Select::changed_between`] compares the states at two instants.
use crate::error::ReadError;
use crate::history::{Instant, to_micros};
use crate::row::{FromRow, Row};
use crate::select::Select;
use crate::value::Value;
use sea_orm::ConnectionTrait;

/// A logical state and the stretch of time in which none of its fields changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Versioned<T> {
    /// The state.
    pub value: T,
    /// First instant the state held.
    pub valid_from: Instant,
    /// First instant it no longer held, `None` if it still does.
    pub valid_to: Option<Instant>,
}

/// What changed for one instance between two instants.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<T> {
    /// The instance key.
    pub id: i64,
    /// The state at the first instant, `None` if no historized field had a value then.
    pub before: Option<T>,
    /// The state at the second instant, `None` if no historized field has a value then.
    pub after: Option<T>,
    /// The fields whose values differ.
    pub changed: Vec<String>,
}

impl<'c> Select<'c> {
    /// Reconstruct the states of every matching instance over time. Each result is a
    /// stretch of time in which none of the read fields changed, oldest first per instance.
    ///
    /// Boundaries come from the historized fields that are selected, filtered or ordered by.
    /// The filter applies to each state, so only states that match are returned. Stretches in
    /// which no such field has a value (before the first record, after a close) are left out.
    /// Paging counts states, not instances.
    pub fn history(self) -> History<'c> {
        History { select: self }
    }

    /// Compare the states at two instants. An instance is included if it matches the filter
    /// at either instant and some selected field differs. Order and paging are ignored.
    pub fn changed_between(self, from: Instant, to: Instant) -> Changes<'c> {
        Changes {
            select: self,
            from: to_micros(from),
            to: to_micros(to),
        }
    }
}

/// States over time. See [`Select::history`].
#[derive(Clone, Debug)]
pub struct History<'c> {
    select: Select<'c>,
}

impl History<'_> {
    /// The statement as SQL text, for logging and tests.
    pub fn sql(&self) -> Result<String, ReadError> {
        self.select.states_sql()
    }

    /// Run the query.
    pub async fn all(&self, db: &impl ConnectionTrait) -> Result<Vec<Versioned<Row>>, ReadError> {
        Ok(self
            .select
            .all_states(db)
            .await?
            .into_iter()
            .map(|(valid_from, valid_to, value)| Versioned {
                value,
                valid_from,
                valid_to,
            })
            .collect())
    }

    /// Run the query for exactly the fields `T` needs, and build a `T` per state.
    pub async fn all_as<T: FromRow>(
        &self,
        db: &impl ConnectionTrait,
    ) -> Result<Vec<Versioned<T>>, ReadError> {
        let h = History {
            select: self.select.clone().select(T::FIELDS.iter().copied()),
        };
        h.all(db)
            .await?
            .into_iter()
            .map(|v| {
                Ok(Versioned {
                    value: T::from_row(&v.value)?,
                    valid_from: v.valid_from,
                    valid_to: v.valid_to,
                })
            })
            .collect()
    }
}

/// Changes between two instants. See [`Select::changed_between`].
#[derive(Clone, Debug)]
pub struct Changes<'c> {
    select: Select<'c>,
    from: Instant,
    to: Instant,
}

impl Changes<'_> {
    /// Run the query. Results are ordered by key.
    pub async fn all(&self, db: &impl ConnectionTrait) -> Result<Vec<Change<Row>>, ReadError> {
        let selected = self.select.bare();
        // States where the filter holds, at each instant, without paging.
        let filter_at = |at: Instant| self.select.unpaged().as_of(at);
        let before = filter_at(self.from).all(db).await?;
        let after = filter_at(self.to).all(db).await?;

        // An instance that matched at one instant still needs its state at the other.
        let mut rows: std::collections::BTreeMap<i64, (Option<Row>, Option<Row>)> =
            std::collections::BTreeMap::new();
        for r in before {
            let id = r.id();
            rows.entry(id).or_default().0 = Some(r);
        }
        for r in after {
            let id = r.id();
            rows.entry(id).or_default().1 = Some(r);
        }
        for (at, pick_before) in [(self.from, true), (self.to, false)] {
            let missing: Vec<i64> = rows
                .iter()
                .filter(|(_, (b, a))| {
                    if pick_before {
                        b.is_none()
                    } else {
                        a.is_none()
                    }
                })
                .map(|(id, _)| *id)
                .collect();
            if missing.is_empty() {
                continue;
            }
            for r in selected.clone().with_ids(missing).as_of(at).all(db).await? {
                let e = rows.entry(r.id()).or_default();
                if pick_before {
                    e.0 = Some(r);
                } else {
                    e.1 = Some(r);
                }
            }
        }

        let mut out = Vec::new();
        for (id, (before, after)) in rows {
            let exists = |r: &Option<Row>| r.as_ref().filter(|r| selected.has_history(r)).cloned();
            let (b, a) = (exists(&before), exists(&after));
            let names: Vec<String> = before
                .iter()
                .chain(after.iter())
                .flat_map(|r| r.fields().map(|(n, _)| n.to_owned()))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let value = |r: &Option<Row>, n: &str| {
                r.as_ref()
                    .and_then(|r| r.get(n))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let mut changed: Vec<String> = names
                .into_iter()
                .filter(|n| value(&b, n) != value(&a, n))
                .collect();
            changed.sort();
            if !changed.is_empty() {
                out.push(Change {
                    id,
                    before: b,
                    after: a,
                    changed,
                });
            }
        }
        Ok(out)
    }

    /// Run the query for exactly the fields `T` needs, and build a `T` per state.
    pub async fn all_as<T: FromRow>(
        &self,
        db: &impl ConnectionTrait,
    ) -> Result<Vec<Change<T>>, ReadError> {
        let c = Changes {
            select: self.select.clone().select(T::FIELDS.iter().copied()),
            ..self.clone()
        };
        c.all(db)
            .await?
            .into_iter()
            .map(|c| {
                Ok(Change {
                    id: c.id,
                    before: c.before.as_ref().map(T::from_row).transpose()?,
                    after: c.after.as_ref().map(T::from_row).transpose()?,
                    changed: c.changed,
                })
            })
            .collect()
    }
}
