//! Physical names for every generated object (scope §5.1).
//!
//! A [`NamingStrategy`] maps model objects to raw names. A [`Namer`] wraps a strategy for one
//! model, shortens names longer than Postgres allows, and rejects the model if two objects end
//! up with the same name.
use crate::anchor::Anchor;
use crate::attribute::{Attribute, AttributeKind, AttributeValue};
use crate::ident::Descriptor;
use crate::knot::Knot;
use crate::model::AnchorModel;
use crate::tie::{Role, RoleTarget, Tie};
use crate::version::Fingerprint;
use std::collections::HashMap;
use std::fmt;

/// Postgres truncates identifiers at this many bytes.
pub const MAX_IDENTIFIER_BYTES: usize = 63;

/// The metadata columns every anchor, attribute and tie table carries (ADR 0007).
pub const METADATA_COLUMNS: [&str; 3] = ["metadata_batch", "metadata_source", "metadata_loaded_at"];

/// Maps model objects to physical names.
///
/// Implementations return raw names. They need not respect the 63-byte limit, since
/// [`Namer`] shortens them. Names must be lower-case ASCII `snake_case`, valid unquoted.
/// Changing what a strategy returns is a breaking change for every deployed database, so
/// [`id`](NamingStrategy::id) must change with it.
pub trait NamingStrategy {
    /// A stable identifier recorded with the model (`anchor`, `readable`).
    fn id(&self) -> &str;

    /// Table of an anchor.
    fn anchor_table(&self, anchor: &Anchor) -> String;
    /// Table of an attribute, static or historized, plain or knotted.
    fn attribute_table(&self, anchor: &Anchor, attribute: &Attribute) -> String;
    /// Table of a knot.
    fn knot_table(&self, knot: &Knot) -> String;
    /// Table of a tie.
    fn tie_table(&self, model: &AnchorModel, tie: &Tie) -> String;

    /// Key column of an anchor table, also the foreign key in its attribute and tie tables.
    fn anchor_key(&self, anchor: &Anchor) -> String;
    /// Key column of a knot table, also the foreign key in knotted attributes and roles.
    fn knot_key(&self, knot: &Knot) -> String;
    /// Column of the `index`th role of `tie`.
    fn role_column(&self, model: &AnchorModel, tie: &Tie, index: usize) -> String;

    /// Value column of a plain attribute or a knot.
    fn value_column(&self) -> String {
        "value".into()
    }
    /// Valid-time range column.
    fn valid_time_column(&self) -> String {
        "valid_during".into()
    }

    /// Latest-state view of an anchor.
    fn latest_view(&self, anchor: &Anchor) -> String;
    /// Point-in-time function of an anchor.
    fn point_in_time_function(&self, anchor: &Anchor) -> String;
    /// Difference function of an anchor.
    fn difference_function(&self, anchor: &Anchor) -> String;

    /// Column of an attribute in the read surface (view and functions). Also the logical field.
    fn attribute_column(&self, attribute: &Attribute) -> String {
        attribute.descriptor.snake_case()
    }
    /// Column holding the key a to-one tie navigation points at (`home_port_id`).
    fn navigation_column(&self, navigation: &Descriptor) -> String {
        format!("{}_id", navigation.snake_case())
    }
    /// Column of `column` in the difference function, as of its first time point.
    fn before_column(&self, column: &str) -> String {
        format!("{column}_before")
    }
    /// Column of `column` in the difference function, as of its second time point.
    fn after_column(&self, column: &str) -> String {
        format!("{column}_after")
    }

    /// Primary key constraint of `table`.
    fn primary_key(&self, table: &str) -> String {
        format!("pk_{table}")
    }
    /// Foreign key constraint on `column` of `table`.
    fn foreign_key(&self, table: &str, column: &str) -> String {
        format!("fk_{table}_{column}")
    }
    /// Constraint that forbids overlapping history in `table`.
    fn exclusion(&self, table: &str) -> String {
        format!("ex_{table}_valid")
    }
    /// Index on `columns` of `table`.
    fn index(&self, table: &str, columns: &[&str]) -> String {
        format!("ix_{table}_{}", columns.join("_"))
    }
    /// Check constraint of `table` about `what` (`valid`).
    fn check_constraint(&self, table: &str, what: &str) -> String {
        format!("ck_{table}_{what}")
    }
    /// Unique constraint or unique index of `table` about `what` (`open`, `value`).
    fn unique(&self, table: &str, what: &str) -> String {
        format!("ux_{table}_{what}")
    }
}

/// Lets a strategy be used by reference or boxed, so code can choose one at run time.
macro_rules! forward_naming {
    ($($ty:ty),*) => {$(
        impl<S: NamingStrategy + ?Sized> NamingStrategy for $ty {
            fn id(&self) -> &str {
                (**self).id()
            }
            fn anchor_table(&self, anchor: &Anchor) -> String {
                (**self).anchor_table(anchor)
            }
            fn attribute_table(&self, anchor: &Anchor, attribute: &Attribute) -> String {
                (**self).attribute_table(anchor, attribute)
            }
            fn knot_table(&self, knot: &Knot) -> String {
                (**self).knot_table(knot)
            }
            fn tie_table(&self, model: &AnchorModel, tie: &Tie) -> String {
                (**self).tie_table(model, tie)
            }
            fn anchor_key(&self, anchor: &Anchor) -> String {
                (**self).anchor_key(anchor)
            }
            fn knot_key(&self, knot: &Knot) -> String {
                (**self).knot_key(knot)
            }
            fn role_column(&self, model: &AnchorModel, tie: &Tie, index: usize) -> String {
                (**self).role_column(model, tie, index)
            }
            fn value_column(&self) -> String {
                (**self).value_column()
            }
            fn valid_time_column(&self) -> String {
                (**self).valid_time_column()
            }
            fn latest_view(&self, anchor: &Anchor) -> String {
                (**self).latest_view(anchor)
            }
            fn point_in_time_function(&self, anchor: &Anchor) -> String {
                (**self).point_in_time_function(anchor)
            }
            fn difference_function(&self, anchor: &Anchor) -> String {
                (**self).difference_function(anchor)
            }
            fn attribute_column(&self, attribute: &Attribute) -> String {
                (**self).attribute_column(attribute)
            }
            fn navigation_column(&self, navigation: &Descriptor) -> String {
                (**self).navigation_column(navigation)
            }
            fn before_column(&self, column: &str) -> String {
                (**self).before_column(column)
            }
            fn after_column(&self, column: &str) -> String {
                (**self).after_column(column)
            }
            fn primary_key(&self, table: &str) -> String {
                (**self).primary_key(table)
            }
            fn foreign_key(&self, table: &str, column: &str) -> String {
                (**self).foreign_key(table, column)
            }
            fn exclusion(&self, table: &str) -> String {
                (**self).exclusion(table)
            }
            fn index(&self, table: &str, columns: &[&str]) -> String {
                (**self).index(table, columns)
            }
            fn check_constraint(&self, table: &str, what: &str) -> String {
                (**self).check_constraint(table, what)
            }
            fn unique(&self, table: &str, what: &str) -> String {
                (**self).unique(table, what)
            }
        }
    )*};
}

forward_naming!(&S, Box<S>);

/// Role target as a lower-case mnemonic.
fn target_mnemonic(role: &Role) -> String {
    role.target.mnemonic().lower()
}

/// Role target as the `snake_case` descriptor, falling back to the mnemonic for an unresolved
/// target (an invalid model).
fn target_descriptor(model: &AnchorModel, role: &Role) -> String {
    let found = match &role.target {
        RoleTarget::Anchor(m) => model.anchor(m).map(|a| a.descriptor.snake_case()),
        RoleTarget::Knot(m) => model.knot(m).map(|k| k.descriptor.snake_case()),
    };
    found.unwrap_or_else(|| target_mnemonic(role))
}

/// Table name of a tie from its participants: binary `{a}_{tie}_{b}`, otherwise
/// `{a}_{b}_..._{tie}`.
fn tie_name(parts: &[String], tie: &Tie) -> String {
    let snake = tie.descriptor.snake_case();
    if parts.len() == 2 {
        format!("{}_{snake}_{}", parts[0], parts[1])
    } else {
        format!("{}_{snake}", parts.join("_"))
    }
}

fn role_column_with(base: &str, role: &Role) -> String {
    match &role.name {
        Some(name) => format!("{base}_id_{}", name.snake_case()),
        None => format!("{base}_id"),
    }
}

/// The default strategy: mnemonics plus descriptors, as in classic Anchor tooling.
///
/// `vs_vessel`, `vs_nam_vessel_name`, `vty_vessel_type`, `vs_is_home_port_of_hb`.
#[derive(Clone, Copy, Debug, Default)]
pub struct AnchorNaming;

impl NamingStrategy for AnchorNaming {
    fn id(&self) -> &str {
        "anchor"
    }

    fn anchor_table(&self, a: &Anchor) -> String {
        format!("{}_{}", a.mnemonic.lower(), a.descriptor.snake_case())
    }

    fn attribute_table(&self, a: &Anchor, at: &Attribute) -> String {
        format!(
            "{}_{}_{}_{}",
            a.mnemonic.lower(),
            at.mnemonic.lower(),
            a.descriptor.snake_case(),
            at.descriptor.snake_case()
        )
    }

    fn knot_table(&self, k: &Knot) -> String {
        format!("{}_{}", k.mnemonic.lower(), k.descriptor.snake_case())
    }

    fn tie_table(&self, _model: &AnchorModel, tie: &Tie) -> String {
        tie_name(
            &tie.roles.iter().map(target_mnemonic).collect::<Vec<_>>(),
            tie,
        )
    }

    fn anchor_key(&self, a: &Anchor) -> String {
        format!("{}_id", a.mnemonic.lower())
    }

    fn knot_key(&self, k: &Knot) -> String {
        format!("{}_id", k.mnemonic.lower())
    }

    fn role_column(&self, _model: &AnchorModel, tie: &Tie, index: usize) -> String {
        let role = &tie.roles[index];
        role_column_with(&target_mnemonic(role), role)
    }

    fn latest_view(&self, a: &Anchor) -> String {
        format!("l{}", self.anchor_table(a))
    }

    fn point_in_time_function(&self, a: &Anchor) -> String {
        format!("p{}", self.anchor_table(a))
    }

    fn difference_function(&self, a: &Anchor) -> String {
        format!("d{}", self.anchor_table(a))
    }
}

/// A strategy without mnemonics: `vessel`, `vessel_name`, `vessel_type`,
/// `vessel_is_home_port_of_harbour`.
///
/// Reads better in ad-hoc SQL, but tables of one anchor no longer share a short prefix and
/// long descriptors reach the 63-byte limit sooner.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadableNaming;

impl NamingStrategy for ReadableNaming {
    fn id(&self) -> &str {
        "readable"
    }

    fn anchor_table(&self, a: &Anchor) -> String {
        a.descriptor.snake_case()
    }

    fn attribute_table(&self, a: &Anchor, at: &Attribute) -> String {
        format!(
            "{}_{}",
            a.descriptor.snake_case(),
            at.descriptor.snake_case()
        )
    }

    fn knot_table(&self, k: &Knot) -> String {
        k.descriptor.snake_case()
    }

    fn tie_table(&self, model: &AnchorModel, tie: &Tie) -> String {
        tie_name(
            &tie.roles
                .iter()
                .map(|r| target_descriptor(model, r))
                .collect::<Vec<_>>(),
            tie,
        )
    }

    fn anchor_key(&self, a: &Anchor) -> String {
        format!("{}_id", a.descriptor.snake_case())
    }

    fn knot_key(&self, k: &Knot) -> String {
        format!("{}_id", k.descriptor.snake_case())
    }

    fn role_column(&self, model: &AnchorModel, tie: &Tie, index: usize) -> String {
        let role = &tie.roles[index];
        role_column_with(&target_descriptor(model, role), role)
    }

    fn latest_view(&self, a: &Anchor) -> String {
        format!("{}_latest", a.descriptor.snake_case())
    }

    fn point_in_time_function(&self, a: &Anchor) -> String {
        format!("{}_at", a.descriptor.snake_case())
    }

    fn difference_function(&self, a: &Anchor) -> String {
        format!("{}_diff", a.descriptor.snake_case())
    }
}

/// Shorten `name` to at most [`MAX_IDENTIFIER_BYTES`]: truncate, then append `_` and 8 hex
/// characters of the SHA-256 of the full name. Shorter names are returned unchanged.
///
/// Names are ASCII, so truncating at a byte offset is safe.
pub fn shorten(name: &str) -> String {
    if name.len() <= MAX_IDENTIFIER_BYTES {
        return name.to_owned();
    }
    let hash = &Fingerprint::of(name.as_bytes()).to_hex()[..8];
    let keep = MAX_IDENTIFIER_BYTES - 9;
    format!("{}_{hash}", name[..keep].trim_end_matches('_'))
}

/// What kind of object a name belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum ObjectKind {
    /// Anchor, attribute, knot or tie table.
    Table,
    /// Latest view.
    View,
    /// Point-in-time or difference function.
    Function,
    /// Primary key constraint.
    PrimaryKey,
    /// Foreign key constraint.
    ForeignKey,
    /// No-overlap constraint.
    Exclusion,
}

impl ObjectKind {
    fn label(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::View => "view",
            Self::Function => "function",
            Self::PrimaryKey => "primary key",
            Self::ForeignKey => "foreign key",
            Self::Exclusion => "exclusion constraint",
        }
    }
}

/// One generated object and its final physical name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct NamedObject {
    /// What it is.
    pub kind: ObjectKind,
    /// What it belongs to, in model terms (`anchor Vessel attribute name`).
    pub owner: String,
    /// The physical name, after shortening.
    pub name: String,
    /// The table the object lives on (itself, for a table).
    pub table: String,
}

/// A problem with the names a strategy produces.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NamingError {
    /// Two objects that would get the same name.
    #[error("{first_kind} for {first} and {second_kind} for {second} would both be named {name:?}")]
    Collision {
        /// The shared physical name.
        name: String,
        /// Kind of the first object.
        first_kind: &'static str,
        /// Model owner of the first object.
        first: String,
        /// Kind of the second object.
        second_kind: &'static str,
        /// Model owner of the second object.
        second: String,
    },
    /// A name that cannot be used unquoted in generated SQL.
    #[error(
        "{kind} for {owner} is named {name:?}, but a name must be lower-case ASCII letters, digits \
         and underscores, and start with a letter or an underscore"
    )]
    InvalidName {
        /// The offending name.
        name: String,
        /// Kind of object.
        kind: &'static str,
        /// Model owner of the object.
        owner: String,
    },
}

impl NamingError {
    /// The name the problem is about.
    pub fn name(&self) -> &str {
        match self {
            Self::Collision { name, .. } | Self::InvalidName { name, .. } => name,
        }
    }
}

/// Whether a name is safe to put into generated SQL: lower-case ASCII letters, digits and
/// underscores, not starting with a digit.
fn is_plain_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Every naming problem found in a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamingErrors(pub Vec<NamingError>);

impl fmt::Display for NamingErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} naming problem(s):", self.0.len())?;
        for e in &self.0 {
            write!(f, "\n  - {e}")?;
        }
        Ok(())
    }
}

impl std::error::Error for NamingErrors {}

/// A naming strategy applied to one model: shortened names, checked for collisions.
#[derive(Clone, Debug)]
pub struct Namer<'m, S> {
    model: &'m AnchorModel,
    strategy: S,
    catalog: Vec<NamedObject>,
}

impl<'m, S: NamingStrategy> Namer<'m, S> {
    /// Name every object of `model` and reject the model if two names collide.
    ///
    /// Tables, views and the constraints that create indexes share one Postgres namespace.
    /// Functions have their own. Foreign key names only need to be unique within their table.
    pub fn new(model: &'m AnchorModel, strategy: S) -> Result<Self, NamingErrors> {
        let mut namer = Self {
            model,
            strategy,
            catalog: Vec::new(),
        };
        namer.catalog = namer.build_catalog();
        namer.check()?;
        Ok(namer)
    }

    /// The model this namer was built for.
    pub fn model(&self) -> &'m AnchorModel {
        self.model
    }

    /// The strategy in use.
    pub fn strategy(&self) -> &S {
        &self.strategy
    }

    /// Every generated object, in model order.
    pub fn catalog(&self) -> &[NamedObject] {
        &self.catalog
    }

    /// A hash of the strategy id and every generated name, independent of declaration order.
    ///
    /// Store it with the model [fingerprint](AnchorModel::fingerprint). If it changes while
    /// the model fingerprint does not, the naming changed, which renames physical objects.
    pub fn fingerprint(&self) -> Fingerprint {
        let mut lines: Vec<String> = self
            .catalog
            .iter()
            .map(|o| format!("{} {} {}", o.kind.label(), o.owner, o.name))
            .collect();
        lines.sort();
        let text = format!(
            "seaorm-anchor-naming/1\nstrategy {}\nschema {}\n{}\n",
            self.strategy.id(),
            self.model.schema,
            lines.join("\n")
        );
        Fingerprint::of(text.as_bytes())
    }

    /// Table of an anchor.
    pub fn anchor_table(&self, anchor: &Anchor) -> String {
        shorten(&self.strategy.anchor_table(anchor))
    }

    /// Table of an attribute.
    pub fn attribute_table(&self, anchor: &Anchor, attribute: &Attribute) -> String {
        shorten(&self.strategy.attribute_table(anchor, attribute))
    }

    /// Table of a knot.
    pub fn knot_table(&self, knot: &Knot) -> String {
        shorten(&self.strategy.knot_table(knot))
    }

    /// Table of a tie.
    pub fn tie_table(&self, tie: &Tie) -> String {
        shorten(&self.strategy.tie_table(self.model, tie))
    }

    /// Key column of an anchor.
    pub fn anchor_key(&self, anchor: &Anchor) -> String {
        shorten(&self.strategy.anchor_key(anchor))
    }

    /// Key column of a knot.
    pub fn knot_key(&self, knot: &Knot) -> String {
        shorten(&self.strategy.knot_key(knot))
    }

    /// Column of the `index`th role of `tie`.
    pub fn role_column(&self, tie: &Tie, index: usize) -> String {
        shorten(&self.strategy.role_column(self.model, tie, index))
    }

    /// Value column.
    pub fn value_column(&self) -> String {
        self.strategy.value_column()
    }

    /// Valid-time column.
    pub fn valid_time_column(&self) -> String {
        self.strategy.valid_time_column()
    }

    /// Metadata columns.
    pub fn metadata_columns(&self) -> [&'static str; 3] {
        METADATA_COLUMNS
    }

    /// Latest-state view of an anchor.
    pub fn latest_view(&self, anchor: &Anchor) -> String {
        shorten(&self.strategy.latest_view(anchor))
    }

    /// Point-in-time function of an anchor.
    pub fn point_in_time_function(&self, anchor: &Anchor) -> String {
        shorten(&self.strategy.point_in_time_function(anchor))
    }

    /// Difference function of an anchor.
    pub fn difference_function(&self, anchor: &Anchor) -> String {
        shorten(&self.strategy.difference_function(anchor))
    }

    /// Primary key of `table` (already shortened).
    pub fn primary_key(&self, table: &str) -> String {
        shorten(&self.strategy.primary_key(table))
    }

    /// Foreign key on `column` of `table`.
    pub fn foreign_key(&self, table: &str, column: &str) -> String {
        shorten(&self.strategy.foreign_key(table, column))
    }

    /// No-overlap constraint of `table`.
    pub fn exclusion(&self, table: &str) -> String {
        shorten(&self.strategy.exclusion(table))
    }

    /// Index on `columns` of `table`.
    pub fn index(&self, table: &str, columns: &[&str]) -> String {
        shorten(&self.strategy.index(table, columns))
    }

    /// Column of an attribute in the read surface.
    pub fn attribute_column(&self, attribute: &Attribute) -> String {
        shorten(&self.strategy.attribute_column(attribute))
    }

    /// Column of a to-one navigation in the read surface.
    pub fn navigation_column(&self, navigation: &Descriptor) -> String {
        shorten(&self.strategy.navigation_column(navigation))
    }

    /// Difference-function column for the first time point.
    pub fn before_column(&self, column: &str) -> String {
        shorten(&self.strategy.before_column(column))
    }

    /// Difference-function column for the second time point.
    pub fn after_column(&self, column: &str) -> String {
        shorten(&self.strategy.after_column(column))
    }

    /// Check constraint of `table` about `what`.
    pub fn check_constraint(&self, table: &str, what: &str) -> String {
        shorten(&self.strategy.check_constraint(table, what))
    }

    /// Unique constraint or unique index of `table` about `what`.
    pub fn unique(&self, table: &str, what: &str) -> String {
        shorten(&self.strategy.unique(table, what))
    }

    fn build_catalog(&self) -> Vec<NamedObject> {
        let mut out = Vec::new();
        let mut add = |kind, owner: &str, table: &str, name: String| {
            out.push(NamedObject {
                kind,
                owner: owner.to_owned(),
                name,
                table: table.to_owned(),
            });
        };

        for knot in &self.model.knots {
            let owner = format!("knot {}", knot.descriptor);
            let table = self.knot_table(knot);
            add(ObjectKind::Table, &owner, &table, table.clone());
            add(
                ObjectKind::PrimaryKey,
                &owner,
                &table,
                self.primary_key(&table),
            );
        }

        for anchor in &self.model.anchors {
            let owner = format!("anchor {}", anchor.descriptor);
            let table = self.anchor_table(anchor);
            let key = self.anchor_key(anchor);
            add(ObjectKind::Table, &owner, &table, table.clone());
            add(
                ObjectKind::PrimaryKey,
                &owner,
                &table,
                self.primary_key(&table),
            );
            add(ObjectKind::View, &owner, &table, self.latest_view(anchor));
            add(
                ObjectKind::Function,
                &format!("{owner} point-in-time"),
                &table,
                self.point_in_time_function(anchor),
            );
            add(
                ObjectKind::Function,
                &format!("{owner} difference"),
                &table,
                self.difference_function(anchor),
            );

            for attr in &anchor.attributes {
                let owner = format!("{owner} attribute {}", attr.descriptor);
                let table = self.attribute_table(anchor, attr);
                add(ObjectKind::Table, &owner, &table, table.clone());
                add(
                    ObjectKind::PrimaryKey,
                    &owner,
                    &table,
                    self.primary_key(&table),
                );
                add(
                    ObjectKind::ForeignKey,
                    &owner,
                    &table,
                    self.foreign_key(&table, &key),
                );
                if let AttributeValue::Knot(m) = &attr.value
                    && let Some(knot) = self.model.knot(m)
                {
                    let column = self.knot_key(knot);
                    add(
                        ObjectKind::ForeignKey,
                        &owner,
                        &table,
                        self.foreign_key(&table, &column),
                    );
                }
                if attr.kind == AttributeKind::Historized {
                    add(
                        ObjectKind::Exclusion,
                        &owner,
                        &table,
                        self.exclusion(&table),
                    );
                }
            }
        }

        for tie in &self.model.ties {
            let owner = format!("tie {}", tie.descriptor);
            let table = self.tie_table(tie);
            add(ObjectKind::Table, &owner, &table, table.clone());
            add(
                ObjectKind::PrimaryKey,
                &owner,
                &table,
                self.primary_key(&table),
            );
            if tie.historized {
                add(
                    ObjectKind::Exclusion,
                    &owner,
                    &table,
                    self.exclusion(&table),
                );
            }
            for i in 0..tie.roles.len() {
                let column = self.role_column(tie, i);
                add(
                    ObjectKind::ForeignKey,
                    &format!("{owner} role {}", i + 1),
                    &table,
                    self.foreign_key(&table, &column),
                );
            }
        }
        out
    }

    fn check(&self) -> Result<(), NamingErrors> {
        // Tables, views and constraints that create indexes share one namespace, functions
        // have their own, and foreign key names are scoped to their table.
        let scope = |o: &NamedObject| match o.kind {
            ObjectKind::Table
            | ObjectKind::View
            | ObjectKind::PrimaryKey
            | ObjectKind::Exclusion => String::new(),
            ObjectKind::Function => "function".to_owned(),
            ObjectKind::ForeignKey => o.table.clone(),
        };
        let mut seen: HashMap<(String, &str), &NamedObject> = HashMap::new();
        let mut errors = Vec::new();
        for o in &self.catalog {
            if !is_plain_name(&o.name) {
                errors.push(NamingError::InvalidName {
                    name: o.name.clone(),
                    kind: o.kind.label(),
                    owner: o.owner.clone(),
                });
            }
            if let Some(first) = seen.insert((scope(o), &o.name), o) {
                errors.push(NamingError::Collision {
                    name: o.name.clone(),
                    first_kind: first.kind.label(),
                    first: first.owner.clone(),
                    second_kind: o.kind.label(),
                    second: o.owner.clone(),
                });
            }
        }
        // Role columns must differ within a tie.
        for tie in &self.model.ties {
            let mut cols: HashMap<String, usize> = HashMap::new();
            for i in 0..tie.roles.len() {
                let name = self.role_column(tie, i);
                if let Some(j) = cols.insert(name.clone(), i) {
                    errors.push(NamingError::Collision {
                        name,
                        first_kind: "role column",
                        first: format!("tie {} role {}", tie.descriptor, j + 1),
                        second_kind: "role column",
                        second: format!("tie {} role {}", tie.descriptor, i + 1),
                    });
                }
            }
        }
        // Column names are not in the catalog, check them here.
        let mut columns: Vec<(&'static str, String, String)> = vec![
            (
                "value column",
                self.value_column(),
                "every attribute".into(),
            ),
            (
                "valid-time column",
                self.valid_time_column(),
                "every historized table".into(),
            ),
        ];
        for k in &self.model.knots {
            columns.push((
                "knot key column",
                self.knot_key(k),
                format!("knot {}", k.descriptor),
            ));
        }
        for a in &self.model.anchors {
            columns.push((
                "anchor key column",
                self.anchor_key(a),
                format!("anchor {}", a.descriptor),
            ));
            for at in &a.attributes {
                columns.push((
                    "attribute column",
                    self.attribute_column(at),
                    format!("attribute {}.{}", a.descriptor, at.descriptor),
                ));
            }
        }
        for tie in &self.model.ties {
            for i in 0..tie.roles.len() {
                columns.push((
                    "role column",
                    self.role_column(tie, i),
                    format!("tie {} role {}", tie.descriptor, i + 1),
                ));
                if let Some(nav) = &tie.roles[i].navigates {
                    columns.push((
                        "navigation column",
                        self.navigation_column(nav),
                        format!("tie {} role {}", tie.descriptor, i + 1),
                    ));
                }
            }
        }
        for (kind, name, owner) in columns {
            if !is_plain_name(&name) {
                errors.push(NamingError::InvalidName { name, kind, owner });
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(NamingErrors(errors))
        }
    }
}
