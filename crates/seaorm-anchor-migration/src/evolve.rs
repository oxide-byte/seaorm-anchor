//! From two model versions to SQL.
use crate::diff::{Change, ChangeKind, Class, ForceKind, Target, diff};
use crate::registry::{self, REGISTRY_TABLE};
use seaorm_anchor_model::{AnchorModel, Namer, NamingStrategy};
use seaorm_anchor_postgres::{Index, Plan, PlanError, Table, TableKind, plan};
use std::fmt;

/// Which destructive or lossy changes a migration may contain. Nothing is allowed by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Force {
    drop: bool,
    historization: bool,
    knot_values: bool,
}

impl Force {
    /// Nothing is allowed: only additive changes.
    pub const fn none() -> Self {
        Self {
            drop: false,
            historization: false,
            knot_values: false,
        }
    }

    /// Everything is allowed. Use it for throwaway databases.
    pub const fn all() -> Self {
        Self {
            drop: true,
            historization: true,
            knot_values: true,
        }
    }

    /// Allow dropping tables, and with them data and history.
    #[must_use]
    pub const fn allow_drops(mut self) -> Self {
        self.drop = true;
        self
    }

    /// Allow turning static attributes and ties into historized ones and back.
    #[must_use]
    pub const fn allow_historization_changes(mut self) -> Self {
        self.historization = true;
        self
    }

    /// Allow editing or removing existing knot values.
    #[must_use]
    pub const fn allow_knot_value_edits(mut self) -> Self {
        self.knot_values = true;
        self
    }

    /// Whether this kind of change is allowed.
    pub const fn allows(&self, kind: ForceKind) -> bool {
        match kind {
            ForceKind::Drop => self.drop,
            ForceKind::Historization => self.historization,
            ForceKind::KnotValues => self.knot_values,
        }
    }
}

/// Why a model change cannot become a migration.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EvolveError {
    /// The model could not be planned.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// The new model does not have a higher version than the old one.
    #[error(
        "the new model has version {to}, which must be higher than the deployed version {from}"
    )]
    VersionNotIncreased {
        /// The old version.
        from: u32,
        /// The new version.
        to: u32,
    },
    /// The naming strategy, or what it produces, changed. Every physical object would be
    /// renamed, which a migration does not do.
    #[error(
        "the naming changed: {0}. Names are identity, so this would rename every table and column. \
         Deploy a new schema and move the data, or go back to the earlier naming"
    )]
    NamingChanged(String),
    /// Changes that cannot be migrated.
    #[error("{}", list("these model changes cannot be migrated", .0))]
    Rejected(Vec<Change>),
    /// Changes that need an explicit force.
    #[error("{}", list_force(.0))]
    NeedsForce(Vec<Change>),
    /// A generated table has the name of the model history table.
    #[error("a table is named {REGISTRY_TABLE}, which the migration history needs")]
    RegistryNameTaken,
}

fn list(head: &str, changes: &[Change]) -> String {
    let mut s = format!("{head}:");
    for c in changes {
        s += &format!("\n  - {c}");
    }
    s
}

fn list_force(changes: &[Change]) -> String {
    let mut s =
        String::from("these model changes destroy or rewrite data and need an explicit force:");
    for c in changes {
        let force = match &c.class {
            Class::Forced(k) => format!(" (allow with {k})"),
            _ => String::new(),
        };
        s += &format!("\n  - {c}{force}");
    }
    s
}

/// A rollback that cannot be done.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("this migration cannot be rolled back: the step \"{step}\" destroys data")]
pub struct Irreversible {
    /// The step that has no inverse.
    pub step: String,
}

/// One group of statements of a migration.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Step {
    /// What the step does.
    pub description: String,
    /// The statements that apply it.
    pub up: Vec<String>,
    /// The statements that undo it, or `None` if it destroys data and has no inverse.
    pub down: Option<Vec<String>>,
}

/// A migration from one model version to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Evolution {
    /// The version it starts from, `None` for the first deployment.
    pub from_version: Option<u32>,
    /// The version it leads to.
    pub to_version: u32,
    /// The model differences it covers.
    pub changes: Vec<Change>,
    /// The steps, in the order they run.
    pub steps: Vec<Step>,
}

impl Evolution {
    /// Every statement of the migration, in order.
    pub fn up_sql(&self) -> Vec<String> {
        self.steps.iter().flat_map(|s| s.up.clone()).collect()
    }

    /// Whether every step can be undone.
    pub fn is_reversible(&self) -> bool {
        self.steps.iter().all(|s| s.down.is_some())
    }

    /// The statements that undo the migration: the steps in reverse order.
    pub fn down_sql(&self) -> Result<Vec<String>, Irreversible> {
        let mut out = Vec::new();
        for s in self.steps.iter().rev() {
            let down = s.down.as_ref().ok_or_else(|| Irreversible {
                step: s.description.clone(),
            })?;
            out.extend(down.iter().cloned());
        }
        Ok(out)
    }

    /// The migration as a readable script with a comment per step.
    pub fn script(&self) -> String {
        let mut out = format!(
            "-- model version {} to {}\n",
            self.from_version
                .map_or("none".to_owned(), |v| v.to_string()),
            self.to_version
        );
        for s in &self.steps {
            out += &format!("\n-- {}\n", s.description);
            for stmt in &s.up {
                out += stmt;
                out.push('\n');
            }
        }
        out
    }
}

fn step(description: impl Into<String>, up: Vec<String>, down: Option<Vec<String>>) -> Step {
    Step {
        description: description.into(),
        up,
        down,
    }
}

fn registry_steps(model: &AnchorModel, strategy: &dyn NamingStrategy, create: bool) -> Step {
    let schema = model.schema.snake_case();
    let naming_fp = Namer::new(model, strategy)
        .map(|n| n.fingerprint().to_hex())
        .unwrap_or_default();
    let mut up = Vec::new();
    if create {
        up.push(registry::create(&schema));
    }
    up.push(registry::record(&schema, model, strategy.id(), &naming_fp));
    let down = if create {
        vec![format!("drop table \"{schema}\".\"{REGISTRY_TABLE}\";")]
    } else {
        vec![registry::forget(&schema, model.version)]
    };
    step(
        format!("record model version {}", model.version),
        up,
        Some(down),
    )
}

fn check_registry_name(p: &Plan) -> Result<(), EvolveError> {
    if p.table(REGISTRY_TABLE).is_some() {
        return Err(EvolveError::RegistryNameTaken);
    }
    Ok(())
}

/// The first deployment of a model: everything is created.
pub fn initial(
    model: &AnchorModel,
    strategy: &dyn NamingStrategy,
) -> Result<Evolution, EvolveError> {
    let p = plan(model, strategy)?;
    check_registry_name(&p)?;
    let schema_stmt = p.schema_statements();
    let mut steps = vec![step(
        "create the schema and extensions",
        schema_stmt,
        Some(vec![format!(
            "drop schema if exists \"{}\" cascade;",
            p.schema
        )]),
    )];
    for t in &p.tables {
        steps.push(step(
            format!("create {} table {}", kind_name(t.kind), t.name),
            p.create_table_statements(&t.name),
            // Dropping the schema removes everything in one go.
            Some(vec![]),
        ));
    }
    for r in &p.reads {
        steps.push(step(
            format!("create the view and functions of {}", r.anchor_table),
            p.create_read_statements(&r.anchor_table),
            Some(vec![]),
        ));
    }
    steps.push(registry_steps(model, strategy, true));
    Ok(Evolution {
        from_version: None,
        to_version: model.version,
        changes: Vec::new(),
        steps,
    })
}

fn kind_name(k: TableKind) -> &'static str {
    match k {
        TableKind::Knot => "knot",
        TableKind::Anchor => "anchor",
        TableKind::Attribute => "attribute",
        TableKind::Tie => "tie",
        _ => "table",
    }
}

/// Names must not change for objects that stay. Returns what differs, if anything.
fn naming_difference(
    old: &AnchorModel,
    old_strategy: &dyn NamingStrategy,
    new: &AnchorModel,
    new_strategy: &dyn NamingStrategy,
) -> Option<String> {
    if old_strategy.id() != new_strategy.id() {
        return Some(format!(
            "the strategy changed from {:?} to {:?}",
            old_strategy.id(),
            new_strategy.id()
        ));
    }
    let (o, n) = (
        Namer::new(old, old_strategy).ok()?,
        Namer::new(new, new_strategy).ok()?,
    );
    for ok in &old.knots {
        if let Some(nk) = new.knot(&ok.mnemonic)
            && ok.descriptor.snake_case() == nk.descriptor.snake_case()
            && o.knot_table(ok) != n.knot_table(nk)
        {
            return Some(format!(
                "knot {}: table {} became {}",
                ok.descriptor,
                o.knot_table(ok),
                n.knot_table(nk)
            ));
        }
    }
    for oa in &old.anchors {
        let Some(na) = new
            .anchor(&oa.mnemonic)
            .filter(|na| na.descriptor.snake_case() == oa.descriptor.snake_case())
        else {
            continue;
        };
        if o.anchor_table(oa) != n.anchor_table(na) {
            return Some(format!(
                "anchor {}: table {} became {}",
                oa.descriptor,
                o.anchor_table(oa),
                n.anchor_table(na)
            ));
        }
        for at in &oa.attributes {
            if let Some(nat) = na.attributes.iter().find(|x| {
                x.mnemonic == at.mnemonic && x.descriptor.snake_case() == at.descriptor.snake_case()
            }) && o.attribute_table(oa, at) != n.attribute_table(na, nat)
            {
                return Some(format!(
                    "attribute {}.{}: table {} became {}",
                    oa.descriptor,
                    at.descriptor,
                    o.attribute_table(oa, at),
                    n.attribute_table(na, nat)
                ));
            }
        }
    }
    for ot in &old.ties {
        if let Some(nt) = new
            .ties
            .iter()
            .find(|t| t.descriptor.snake_case() == ot.descriptor.snake_case())
            && o.tie_table(ot) != n.tie_table(nt)
        {
            return Some(format!(
                "tie {}: table {} became {}",
                ot.descriptor,
                o.tie_table(ot),
                n.tie_table(nt)
            ));
        }
    }
    None
}

/// Plan the migration from `old` to `new`.
///
/// Additive changes are automatic. Destructive or lossy changes need the matching [`Force`],
/// and renames, type changes and changed tie roles are always rejected, with an explanation.
pub fn evolve(
    old: &AnchorModel,
    old_strategy: &dyn NamingStrategy,
    new: &AnchorModel,
    new_strategy: &dyn NamingStrategy,
    force: &Force,
) -> Result<Evolution, EvolveError> {
    if new.version <= old.version {
        return Err(EvolveError::VersionNotIncreased {
            from: old.version,
            to: new.version,
        });
    }
    if let Some(d) = naming_difference(old, old_strategy, new, new_strategy) {
        return Err(EvolveError::NamingChanged(d));
    }
    let changes = diff(old, new);
    let rejected: Vec<Change> = changes
        .iter()
        .filter(|c| c.class == Class::Rejected)
        .cloned()
        .collect();
    if !rejected.is_empty() {
        return Err(EvolveError::Rejected(rejected));
    }
    let needs: Vec<Change> = changes
        .iter()
        .filter(|c| matches!(&c.class, Class::Forced(k) if !force.allows(*k)))
        .cloned()
        .collect();
    if !needs.is_empty() {
        return Err(EvolveError::NeedsForce(needs));
    }

    let p_old = plan(old, old_strategy)?;
    let p_new = plan(new, new_strategy)?;
    check_registry_name(&p_new)?;
    let namer = Namer::new(new, new_strategy).map_err(PlanError::Naming)?;

    let mut steps = Vec::new();

    // 1. Views and functions that change or go away, before the tables they read.
    for r in &p_old.reads {
        if p_new.reads.iter().find(|n| n.anchor == r.anchor) != Some(r) {
            steps.push(step(
                format!("drop the view and functions of {}", r.anchor_table),
                p_old.drop_read_statements(&r.anchor_table),
                Some(p_old.create_read_statements(&r.anchor_table)),
            ));
        }
    }

    // 2. Removed tables, ties first, then what they referred to.
    let mut removed: Vec<&Table> = p_old
        .tables
        .iter()
        .filter(|t| p_new.table(&t.name).is_none())
        .collect();
    let rank = |k: TableKind| match k {
        TableKind::Tie => 0,
        TableKind::Attribute => 1,
        TableKind::Anchor => 2,
        TableKind::Knot => 3,
        _ => 4,
    };
    removed.sort_by_key(|t| rank(t.kind));
    for t in removed {
        steps.push(step(
            format!("drop {} table {} and its data", kind_name(t.kind), t.name),
            vec![p_old.drop_table_statement(&t.name)],
            None,
        ));
    }

    // 3. New tables, in dependency order.
    for t in p_new
        .tables
        .iter()
        .filter(|t| p_old.table(&t.name).is_none())
    {
        steps.push(step(
            format!("create {} table {}", kind_name(t.kind), t.name),
            p_new.create_table_statements(&t.name),
            Some(vec![p_new.drop_table_statement(&t.name)]),
        ));
    }

    // 4. Static attributes and ties that become historized, or back.
    for c in &changes {
        let ChangeKind::ChangeHistorization { target, historized } = &c.kind else {
            continue;
        };
        let name = match target {
            Target::Attribute { anchor, attribute } => {
                let a = new
                    .anchor(anchor)
                    .expect("the anchor exists in the new model");
                let at = a
                    .attributes
                    .iter()
                    .find(|x| &x.mnemonic == attribute)
                    .expect("the attribute exists");
                namer.attribute_table(a, at)
            }
            Target::Tie(key) => {
                let t = new
                    .ties
                    .iter()
                    .find(|t| &t.descriptor.snake_case() == key)
                    .expect("the tie exists");
                namer.tie_table(t)
            }
        };
        let (to, from) = (
            p_new
                .table(&name)
                .expect("the table exists in the new plan"),
            p_old
                .table(&name)
                .expect("the table exists in the old plan"),
        );
        steps.push(step(
            format!(
                "{} table {name}",
                if *historized {
                    "add history to"
                } else {
                    "remove history from"
                }
            ),
            reshape(&p_new, from, to),
            None,
        ));
    }

    // 5. Knot values.
    for c in &changes {
        match &c.kind {
            ChangeKind::AddKnotValue { knot, id, label } => {
                let (t, key, value) = knot_table(&p_new, &namer, new, knot);
                let (ins, del) = (
                    insert_value(&p_new, &t, &key, &value, *id, label),
                    delete_value(&p_new, &t, &key, *id),
                );
                steps.push(step(c.description.clone(), vec![ins], Some(vec![del])));
            }
            ChangeKind::ChangeKnotLabel { knot, id, from, to } => {
                let (t, key, value) = knot_table(&p_new, &namer, new, knot);
                steps.push(step(
                    c.description.clone(),
                    vec![update_value(&p_new, &t, &key, &value, *id, to)],
                    Some(vec![update_value(&p_new, &t, &key, &value, *id, from)]),
                ));
            }
            ChangeKind::RemoveKnotValue { knot, id, label } => {
                let (t, key, value) = knot_table(
                    &p_old,
                    &Namer::new(old, old_strategy).map_err(PlanError::Naming)?,
                    old,
                    knot,
                );
                steps.push(step(
                    c.description.clone(),
                    vec![delete_value(&p_old, &t, &key, *id)],
                    Some(vec![insert_value(&p_old, &t, &key, &value, *id, label)]),
                ));
            }
            _ => {}
        }
    }

    // 6. New and changed views and functions.
    for r in &p_new.reads {
        if p_old.reads.iter().find(|o| o.anchor == r.anchor) != Some(r) {
            steps.push(step(
                format!("create the view and functions of {}", r.anchor_table),
                p_new.create_read_statements(&r.anchor_table),
                Some(p_new.drop_read_statements(&r.anchor_table)),
            ));
        }
    }

    // 7. Record the version.
    steps.push(registry_steps(new, new_strategy, false));

    Ok(Evolution {
        from_version: Some(old.version),
        to_version: new.version,
        changes,
        steps,
    })
}

fn knot_table(
    p: &Plan,
    namer: &Namer<'_, &dyn NamingStrategy>,
    model: &AnchorModel,
    knot: &seaorm_anchor_model::Mnemonic,
) -> (String, String, String) {
    let k = model.knot(knot).expect("the knot exists");
    let name = namer.knot_table(k);
    let t = p.table(&name).expect("the knot table exists");
    (name, t.columns[0].name.clone(), t.columns[1].name.clone())
}

fn quoted(p: &Plan, table: &str) -> String {
    format!("\"{}\".\"{table}\"", p.schema)
}

fn literal(s: &str) -> String {
    seaorm_anchor_postgres::sql_literal(s)
}

fn insert_value(p: &Plan, t: &str, key: &str, value: &str, id: i16, label: &str) -> String {
    format!(
        "insert into {} (\"{key}\", \"{value}\") values ({id}, {});",
        quoted(p, t),
        literal(label)
    )
}

fn update_value(p: &Plan, t: &str, key: &str, value: &str, id: i16, label: &str) -> String {
    format!(
        "update {} set \"{value}\" = {} where \"{key}\" = {id};",
        quoted(p, t),
        literal(label)
    )
}

fn delete_value(p: &Plan, t: &str, key: &str, id: i16) -> String {
    format!("delete from {} where \"{key}\" = {id};", quoted(p, t))
}

/// Statements that turn the table `from` into the table `to`, which differ only in whether
/// they keep history.
fn reshape(p: &Plan, from: &Table, to: &Table) -> Vec<String> {
    let t = quoted(p, &to.name);
    let cols = |c: &[String]| {
        c.iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let only_in = |a: &Table, b: &Table| -> Vec<Index> {
        a.indexes
            .iter()
            .filter(|i| !b.indexes.contains(i))
            .cloned()
            .collect()
    };
    let (gone, added) = (only_in(from, to), only_in(to, from));
    let mut out = Vec::new();
    if let Some(range) = &to.primary_key.without_overlaps {
        // static to historized: existing rows start when they were loaded.
        let loaded = to
            .columns
            .iter()
            .find(|c| c.default.as_deref() == Some("now()"))
            .map_or("metadata_loaded_at", |c| c.name.as_str());
        out.push(format!(
            "alter table {t} drop constraint \"{}\";",
            from.primary_key.name
        ));
        out.extend(gone.iter().map(|i| p.drop_index_statement(&i.name)));
        out.push(format!("alter table {t} add column \"{range}\" tstzrange;"));
        out.push(format!(
            "update {t} set \"{range}\" = tstzrange(\"{loaded}\", null);"
        ));
        out.push(format!(
            "alter table {t} alter column \"{range}\" set not null;"
        ));
        for c in &to.checks {
            out.push(format!(
                "alter table {t} add constraint \"{}\" check ({});",
                c.name, c.expression
            ));
        }
        out.push(format!(
            "alter table {t} add constraint \"{}\" primary key ({}, \"{range}\" without overlaps);",
            to.primary_key.name,
            cols(&to.primary_key.columns)
        ));
    } else if let Some(range) = &from.primary_key.without_overlaps {
        // historized to static: keep the current value only.
        out.extend(gone.iter().map(|i| p.drop_index_statement(&i.name)));
        out.push(format!("delete from {t} where not upper_inf(\"{range}\");"));
        for c in &from.checks {
            out.push(format!("alter table {t} drop constraint \"{}\";", c.name));
        }
        out.push(format!(
            "alter table {t} drop constraint \"{}\";",
            from.primary_key.name
        ));
        out.push(format!("alter table {t} drop column \"{range}\";"));
        out.push(format!(
            "alter table {t} add constraint \"{}\" primary key ({});",
            to.primary_key.name,
            cols(&to.primary_key.columns)
        ));
    }
    out.extend(added.iter().map(|i| p.create_index_statement(to, i)));
    out
}

impl fmt::Display for Evolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.script())
    }
}
