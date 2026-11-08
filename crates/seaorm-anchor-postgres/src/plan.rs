//! The physical plan: tables, columns, constraints and indexes as data, before any SQL text.
use std::collections::HashMap;

/// A column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Column name.
    pub name: String,
    /// Postgres type.
    pub ty: String,
    /// Whether `NULL` is allowed.
    pub nullable: bool,
    /// `generated always as identity`.
    pub identity: bool,
    /// Default expression.
    pub default: Option<String>,
}

/// A primary key, optionally temporal (`valid_during WITHOUT OVERLAPS`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrimaryKey {
    /// Constraint name.
    pub name: String,
    /// Key columns.
    pub columns: Vec<String>,
    /// The range column that must not overlap per key, if temporal.
    pub without_overlaps: Option<String>,
}

/// A unique constraint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unique {
    /// Constraint name.
    pub name: String,
    /// Columns.
    pub columns: Vec<String>,
}

/// A foreign key to the primary key column of another table in the same schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    /// Constraint name.
    pub name: String,
    /// Referencing column.
    pub column: String,
    /// Referenced table.
    pub table: String,
    /// Referenced column.
    pub referenced_column: String,
}

/// A check constraint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// Constraint name.
    pub name: String,
    /// Boolean SQL expression.
    pub expression: String,
}

/// An index created after the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    /// Index name.
    pub name: String,
    /// Indexed columns.
    pub columns: Vec<String>,
    /// `create unique index`.
    pub unique: bool,
    /// Partial index predicate.
    pub predicate: Option<String>,
}

/// What a table stores, for readers of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// A knot.
    Knot,
    /// An anchor.
    Anchor,
    /// A static or historized attribute.
    Attribute,
    /// A tie.
    Tie,
}

/// A table with everything attached to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Table name, unqualified.
    pub name: String,
    /// What the table stores.
    pub kind: TableKind,
    /// Columns in order.
    pub columns: Vec<Column>,
    /// Primary key.
    pub primary_key: PrimaryKey,
    /// Unique constraints.
    pub uniques: Vec<Unique>,
    /// Foreign keys.
    pub foreign_keys: Vec<ForeignKey>,
    /// Check constraints.
    pub checks: Vec<Check>,
    /// Indexes.
    pub indexes: Vec<Index>,
    /// Rows inserted after creation (knot values). Each row has one SQL literal per column.
    pub seed_rows: Vec<Vec<String>>,
}

/// A complete physical plan for one model, in creation order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Schema all tables live in.
    pub schema: String,
    /// Extensions required (`btree_gist`).
    pub extensions: Vec<String>,
    /// Tables in dependency order: knots, anchors with their attributes, ties.
    pub tables: Vec<Table>,
}

/// A name used twice in the plan.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{what} {name:?} is defined twice ({first} and {second})")]
pub struct NameClash {
    /// Kind of object (`relation`, or `constraint on table x`).
    pub what: String,
    /// The shared name.
    pub name: String,
    /// First user.
    pub first: String,
    /// Second user.
    pub second: String,
}

impl Plan {
    /// The table with this name.
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.name == name)
    }

    /// Check the plan for duplicate names.
    ///
    /// Tables, indexes and the constraints that create indexes (primary key, unique) share
    /// Postgres' relation namespace. Constraint names must also be unique per table.
    pub fn check_names(&self) -> Vec<NameClash> {
        let mut clashes = Vec::new();
        let mut seen: HashMap<String, String> = HashMap::new();
        let mut add = |name: &str, user: String, clashes: &mut Vec<NameClash>| {
            if let Some(first) = seen.insert(name.to_owned(), user.clone()) {
                clashes.push(NameClash {
                    what: "relation".into(),
                    name: name.to_owned(),
                    first,
                    second: user,
                });
            }
        };
        for t in &self.tables {
            add(&t.name, format!("table {}", t.name), &mut clashes);
            add(
                &t.primary_key.name,
                format!("primary key of {}", t.name),
                &mut clashes,
            );
            for u in &t.uniques {
                add(&u.name, format!("unique of {}", t.name), &mut clashes);
            }
            for i in &t.indexes {
                add(&i.name, format!("index on {}", t.name), &mut clashes);
            }
            let mut local: HashMap<&str, ()> = HashMap::new();
            let names = std::iter::once(t.primary_key.name.as_str())
                .chain(t.uniques.iter().map(|u| u.name.as_str()))
                .chain(t.foreign_keys.iter().map(|f| f.name.as_str()))
                .chain(t.checks.iter().map(|c| c.name.as_str()));
            for n in names {
                if local.insert(n, ()).is_some() {
                    clashes.push(NameClash {
                        what: format!("constraint on table {}", t.name),
                        name: n.to_owned(),
                        first: t.name.clone(),
                        second: t.name.clone(),
                    });
                }
            }
        }
        clashes
    }
}
