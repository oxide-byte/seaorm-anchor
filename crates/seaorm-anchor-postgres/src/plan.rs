//! The physical plan: tables, columns, constraints and indexes as data, before any SQL text.
use seaorm_anchor_model::{DataType, Mnemonic, RoleTarget};
use std::collections::{HashMap, HashSet};

/// A column.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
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
#[non_exhaustive]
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
#[non_exhaustive]
pub struct Unique {
    /// Constraint name.
    pub name: String,
    /// Columns.
    pub columns: Vec<String>,
}

/// A foreign key to the primary key column of another table in the same schema.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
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
#[non_exhaustive]
pub struct Check {
    /// Constraint name.
    pub name: String,
    /// Boolean SQL expression.
    pub expression: String,
}

/// An index created after the table.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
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
#[non_exhaustive]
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
#[non_exhaustive]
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

/// Where a read-surface column comes from: one attribute or tie table joined to the anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReadSource {
    /// Attribute or tie table.
    pub table: String,
    /// Column of `table` that joins to the anchor key.
    pub key_column: String,
    /// Column of `table` that holds the value (or the key of the other tie role).
    pub value_column: String,
    /// Whether `table` has `valid_during`.
    pub historized: bool,
    /// For a knotted attribute: the knot lookup that turns the key into a value.
    pub knot: Option<KnotLookup>,
}

/// Resolve a knot key to its value.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct KnotLookup {
    /// Knot table.
    pub table: String,
    /// Key column of the knot table.
    pub key_column: String,
    /// Value column of the knot table.
    pub value_column: String,
}

/// What a read-surface column holds, in model terms.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReadType {
    /// A plain attribute value.
    Data(DataType),
    /// A knotted attribute, read as the knot's text value.
    Knot(Mnemonic),
    /// The key of the other role in a to-one tie.
    Reference(RoleTarget),
}

/// One column of an anchor's read surface.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReadColumn {
    /// Column name in the view and functions.
    pub name: String,
    /// Postgres type of the column.
    pub ty: String,
    /// What the column holds in model terms.
    pub read_type: ReadType,
    /// The logical field is not optional: an instance cannot exist without it.
    pub required: bool,
    /// Where the value comes from.
    pub source: ReadSource,
    /// The type has no equality operator (a custom type such as `point`), so the difference
    /// function compares the text form.
    pub compare_as_text: bool,
}

/// The read surface of one anchor: latest view, point-in-time and difference functions.
///
/// One row per anchor row, a column per attribute and per to-one tie navigation, `NULL`
/// where no value exists. "Latest" is the open row (`upper_inf(valid_during)`), a
/// point in time is the row whose range contains it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReadSurface {
    /// Mnemonic of the anchor.
    pub anchor: Mnemonic,
    /// Anchor table.
    pub anchor_table: String,
    /// Anchor key column.
    pub key_column: String,
    /// SQL type of the key.
    pub key_type: String,
    /// Name of the latest view.
    pub view: String,
    /// Name of the point-in-time function.
    pub pit_function: String,
    /// Name of the difference function.
    pub diff_function: String,
    /// Valid-time column in historized tables.
    pub valid_time_column: String,
    /// Columns after the key, attributes first, then navigations.
    pub columns: Vec<ReadColumn>,
    /// The difference function's `(before, after)` column names, one pair per entry of `columns`.
    pub diff_columns: Vec<(String, String)>,
}

/// One role of a tie, as the runtime sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TieRoleSurface {
    /// The role's name: its explicit name, or the snake_case descriptor of its target.
    pub name: String,
    /// Column holding the role's key.
    pub column: String,
    /// The anchor or knot playing the role.
    pub target: RoleTarget,
    /// Identifier roles together make a tie row unique.
    pub identifier: bool,
    /// Navigation from the role's anchor to the other partners, if the role declares one.
    pub navigates: Option<seaorm_anchor_model::Descriptor>,
}

/// A tie as the runtime sees it: its table and roles in declared order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TieSurface {
    /// The tie descriptor as written (`isHomePortOf`).
    pub tie: seaorm_anchor_model::Descriptor,
    /// Tie table.
    pub table: String,
    /// Whether the tie keeps history.
    pub historized: bool,
    /// Valid-time column, present when historized.
    pub valid_time_column: String,
    /// Roles in declared order.
    pub roles: Vec<TieRoleSurface>,
}

/// A complete physical plan for one model, in creation order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Plan {
    /// Schema all tables live in.
    pub schema: String,
    /// Extensions required (`btree_gist`).
    pub extensions: Vec<String>,
    /// Tables in dependency order: knots, anchors with their attributes, ties.
    pub tables: Vec<Table>,
    /// One read surface per anchor, ordered by anchor mnemonic. Created after all tables.
    pub reads: Vec<ReadSurface>,
    /// One surface per tie, ordered by table name.
    pub ties: Vec<TieSurface>,
}

/// A name used twice in the plan.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{what} {name:?} is defined twice ({first} and {second})")]
#[non_exhaustive]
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
        let mut functions: HashMap<&str, String> = HashMap::new();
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
        for r in &self.reads {
            add(&r.view, format!("view of {}", r.anchor_table), &mut clashes);
            let mut columns: HashSet<&str> = HashSet::new();
            columns.insert(&r.key_column);
            for c in &r.columns {
                if !columns.insert(&c.name) {
                    clashes.push(NameClash {
                        what: format!("column of view {}", r.view),
                        name: c.name.clone(),
                        first: r.anchor_table.clone(),
                        second: r.anchor_table.clone(),
                    });
                }
            }
            for f in [&r.pit_function, &r.diff_function] {
                if let Some(first) = functions.insert(f, format!("function of {}", r.anchor_table))
                {
                    clashes.push(NameClash {
                        what: "function".into(),
                        name: f.clone(),
                        first,
                        second: format!("function of {}", r.anchor_table),
                    });
                }
            }
        }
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
            let mut local: HashSet<&str> = HashSet::new();
            let names = std::iter::once(t.primary_key.name.as_str())
                .chain(t.uniques.iter().map(|u| u.name.as_str()))
                .chain(t.foreign_keys.iter().map(|f| f.name.as_str()))
                .chain(t.checks.iter().map(|c| c.name.as_str()));
            for n in names {
                if !local.insert(n) {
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
