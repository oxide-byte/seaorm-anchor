//! Comparing two versions of a model.
//!
//! Evolution is add-only: new objects are created, existing tables are never altered. A change
//! is classified by what it would do to a deployed database.
use seaorm_anchor_model::{
    Anchor, AnchorModel, Attribute, AttributeKind, AttributeValue, Knot, Mnemonic, RoleTarget, Tie,
};
use std::collections::BTreeMap;
use std::fmt;

/// An explicit permission to run a destructive or lossy change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum ForceKind {
    /// Drop tables, and the data and history in them.
    Drop,
    /// Turn a static attribute or tie into a historized one, or the other way round.
    Historization,
    /// Edit or remove existing values of a knot.
    KnotValues,
}

impl fmt::Display for ForceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Drop => "Force::allow_drops()",
            Self::Historization => "Force::allow_historization_changes()",
            Self::KnotValues => "Force::allow_knot_value_edits()",
        })
    }
}

/// What a change does to a deployed database.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Class {
    /// Adds objects. Runs automatically, and can be undone by dropping what it added.
    Additive,
    /// Changes only the generated views and functions, or logical rules. No data is touched.
    Derived,
    /// Destroys or rewrites data. Runs only with the matching [`ForceKind`].
    Forced(ForceKind),
    /// Cannot be done as a migration.
    Rejected,
}

/// The thing whose history a change converts.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Target {
    /// An attribute of an anchor.
    Attribute {
        /// The anchor.
        anchor: Mnemonic,
        /// The attribute.
        attribute: Mnemonic,
    },
    /// A tie, by its snake_case descriptor.
    Tie(String),
}

/// One difference between two model versions.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChangeKind {
    /// A new knot.
    AddKnot(Mnemonic),
    /// A new value of an existing knot.
    AddKnotValue {
        /// The knot.
        knot: Mnemonic,
        /// The key of the value.
        id: i16,
        /// The label.
        label: String,
    },
    /// A new anchor, with its attributes.
    AddAnchor(Mnemonic),
    /// A new attribute of an existing anchor.
    AddAttribute {
        /// The anchor.
        anchor: Mnemonic,
        /// The attribute.
        attribute: Mnemonic,
    },
    /// A new tie.
    AddTie(String),
    /// An attribute became required or optional. Only the runtime rules change.
    SetRequired {
        /// The anchor.
        anchor: Mnemonic,
        /// The attribute.
        attribute: Mnemonic,
        /// The new setting.
        required: bool,
    },
    /// A role got, lost or changed its navigation name.
    SetNavigation {
        /// The tie.
        tie: String,
        /// The role, counted from 1.
        role: usize,
    },
    /// A static attribute or tie became historized, or the other way round.
    ChangeHistorization {
        /// What changed.
        target: Target,
        /// Whether it is historized in the new version.
        historized: bool,
    },
    /// An existing knot value got another label.
    ChangeKnotLabel {
        /// The knot.
        knot: Mnemonic,
        /// The key.
        id: i16,
        /// The old label.
        from: String,
        /// The new label.
        to: String,
    },
    /// An existing knot value is gone.
    RemoveKnotValue {
        /// The knot.
        knot: Mnemonic,
        /// The key.
        id: i16,
        /// The label it had.
        label: String,
    },
    /// A knot is gone.
    RemoveKnot(Mnemonic),
    /// An anchor is gone.
    RemoveAnchor(Mnemonic),
    /// An attribute is gone.
    RemoveAttribute {
        /// The anchor.
        anchor: Mnemonic,
        /// The attribute.
        attribute: Mnemonic,
    },
    /// A tie is gone.
    RemoveTie(String),
    /// A descriptor changed. Names are identity, so this is a different object.
    Rename {
        /// What kind of object.
        what: &'static str,
        /// The old name.
        from: String,
        /// The new name.
        to: String,
    },
    /// An attribute holds another kind of value.
    ChangeType {
        /// The anchor.
        anchor: Mnemonic,
        /// The attribute.
        attribute: Mnemonic,
        /// What it held.
        from: String,
        /// What it holds now.
        to: String,
    },
    /// The roles of a tie changed.
    ChangeTie {
        /// The tie.
        tie: String,
        /// What differs.
        detail: String,
    },
}

/// A difference between two model versions, classified.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Change {
    /// What changed.
    pub kind: ChangeKind,
    /// What it does to a deployed database.
    pub class: Class,
    /// A one-line description.
    pub description: String,
    /// Why it is not automatic, and what to do instead. Empty for additive changes.
    pub advice: String,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description)?;
        if !self.advice.is_empty() {
            write!(f, ": {}", self.advice)?;
        }
        Ok(())
    }
}

fn additive(kind: ChangeKind, description: String) -> Change {
    Change {
        kind,
        class: Class::Additive,
        description,
        advice: String::new(),
    }
}

fn derived(kind: ChangeKind, description: String, advice: &str) -> Change {
    Change {
        kind,
        class: Class::Derived,
        description,
        advice: advice.to_owned(),
    }
}

fn forced(kind: ChangeKind, force: ForceKind, description: String, advice: String) -> Change {
    Change {
        kind,
        class: Class::Forced(force),
        description,
        advice,
    }
}

fn rejected(kind: ChangeKind, description: String, advice: String) -> Change {
    Change {
        kind,
        class: Class::Rejected,
        description,
        advice,
    }
}

fn value_text(a: &Attribute) -> String {
    match &a.value {
        AttributeValue::Data(t) => format!("{t:?}"),
        AttributeValue::Knot(k) => format!("knot {k}"),
    }
}

const RENAME_ADVICE: &str = "names are identity, so this is a different object and the old one \
    stays. Keep the old name, or add the new object next to it and remove the old one with an explicit force";

fn rename(what: &'static str, from: &str, to: &str) -> Change {
    rejected(
        ChangeKind::Rename {
            what,
            from: from.to_owned(),
            to: to.to_owned(),
        },
        format!("renaming {what} {from} to {to}"),
        RENAME_ADVICE.to_owned(),
    )
}

/// Compare two versions of a model. The result is empty if they describe the same objects.
pub fn diff(old: &AnchorModel, new: &AnchorModel) -> Vec<Change> {
    let mut out = Vec::new();
    if old.schema.snake_case() != new.schema.snake_case() {
        out.push(rename(
            "schema",
            &old.schema.snake_case(),
            &new.schema.snake_case(),
        ));
    }
    diff_knots(old, new, &mut out);
    diff_anchors(old, new, &mut out);
    diff_ties(old, new, &mut out);
    out
}

fn by_mnemonic<T>(items: &[T], key: impl Fn(&T) -> &Mnemonic) -> BTreeMap<&Mnemonic, &T> {
    items.iter().map(|i| (key(i), i)).collect()
}

fn diff_knots(old: &AnchorModel, new: &AnchorModel, out: &mut Vec<Change>) {
    let (o, n) = (
        by_mnemonic(&old.knots, |k| &k.mnemonic),
        by_mnemonic(&new.knots, |k| &k.mnemonic),
    );
    for (m, k) in &n {
        if !o.contains_key(m) {
            out.push(additive(
                ChangeKind::AddKnot((*m).clone()),
                format!("new knot {} ({})", k.descriptor, m),
            ));
        }
    }
    for (m, ok) in &o {
        let Some(nk) = n.get(m) else {
            out.push(forced(
                ChangeKind::RemoveKnot((*m).clone()),
                ForceKind::Drop,
                format!("removing knot {} ({})", ok.descriptor, m),
                "drops the knot table, and fails while any attribute or tie still refers to it"
                    .into(),
            ));
            continue;
        };
        if ok.descriptor.snake_case() != nk.descriptor.snake_case() {
            out.push(rename(
                "knot",
                ok.descriptor.as_str(),
                nk.descriptor.as_str(),
            ));
            continue;
        }
        diff_knot_values(ok, nk, out);
    }
}

fn diff_knot_values(old: &Knot, new: &Knot, out: &mut Vec<Change>) {
    let o: BTreeMap<i16, &str> = old
        .values
        .iter()
        .map(|v| (v.id, v.value.as_str()))
        .collect();
    let n: BTreeMap<i16, &str> = new
        .values
        .iter()
        .map(|v| (v.id, v.value.as_str()))
        .collect();
    for (id, label) in &n {
        match o.get(id) {
            None => out.push(additive(
                ChangeKind::AddKnotValue {
                    knot: new.mnemonic.clone(),
                    id: *id,
                    label: (*label).to_owned(),
                },
                format!("new value {label:?} (id {id}) of knot {}", new.descriptor),
            )),
            Some(before) if before != label => out.push(forced(
                ChangeKind::ChangeKnotLabel {
                    knot: new.mnemonic.clone(),
                    id: *id,
                    from: (*before).to_owned(),
                    to: (*label).to_owned(),
                },
                ForceKind::KnotValues,
                format!("value {id} of knot {} changes from {before:?} to {label:?}", new.descriptor),
                "knot values are immutable and every row that uses id {id} would read differently. \
                 Add a new value instead"
                    .replace("{id}", &id.to_string()),
            )),
            Some(_) => {}
        }
    }
    for (id, label) in &o {
        if !n.contains_key(id) {
            out.push(forced(
                ChangeKind::RemoveKnotValue {
                    knot: old.mnemonic.clone(),
                    id: *id,
                    label: (*label).to_owned(),
                },
                ForceKind::KnotValues,
                format!(
                    "removing value {label:?} (id {id}) of knot {}",
                    old.descriptor
                ),
                "fails while any row still uses it. Keep the value in the model".into(),
            ));
        }
    }
}

fn diff_anchors(old: &AnchorModel, new: &AnchorModel, out: &mut Vec<Change>) {
    let (o, n) = (
        by_mnemonic(&old.anchors, |a| &a.mnemonic),
        by_mnemonic(&new.anchors, |a| &a.mnemonic),
    );
    for (m, a) in &n {
        if !o.contains_key(m) {
            out.push(additive(
                ChangeKind::AddAnchor((*m).clone()),
                format!(
                    "new anchor {} ({}) with {} attribute(s)",
                    a.descriptor,
                    m,
                    a.attributes.len()
                ),
            ));
        }
    }
    for (m, oa) in &o {
        match n.get(m) {
            None => out.push(forced(
                ChangeKind::RemoveAnchor((*m).clone()),
                ForceKind::Drop,
                format!("removing anchor {} ({})", oa.descriptor, m),
                "drops the anchor table, every instance and, with their own removals, its attributes and ties".into(),
            )),
            Some(na) if oa.descriptor.snake_case() != na.descriptor.snake_case() => {
                out.push(rename("anchor", oa.descriptor.as_str(), na.descriptor.as_str()));
            }
            Some(na) => diff_attributes(oa, na, out),
        }
    }
}

fn diff_attributes(old: &Anchor, new: &Anchor, out: &mut Vec<Change>) {
    let (o, n) = (
        by_mnemonic(&old.attributes, |a| &a.mnemonic),
        by_mnemonic(&new.attributes, |a| &a.mnemonic),
    );
    let added: Vec<&&Attribute> = n
        .iter()
        .filter(|(m, _)| !o.contains_key(*m))
        .map(|(_, a)| a)
        .collect();
    for a in &added {
        out.push(additive(
            ChangeKind::AddAttribute {
                anchor: new.mnemonic.clone(),
                attribute: a.mnemonic.clone(),
            },
            format!(
                "new attribute {}.{} ({})",
                new.descriptor, a.descriptor, a.mnemonic
            ),
        ));
    }
    for (m, oa) in &o {
        let Some(na) = n.get(m) else {
            let twin = added
                .iter()
                .find(|a| a.kind == oa.kind && value_text(a) == value_text(oa))
                .map(|a| {
                    format!(
                        ". It looks like a rename to {} ({}), and names are identity",
                        a.descriptor, a.mnemonic
                    )
                })
                .unwrap_or_default();
            out.push(forced(
                ChangeKind::RemoveAttribute {
                    anchor: old.mnemonic.clone(),
                    attribute: (*m).clone(),
                },
                ForceKind::Drop,
                format!(
                    "removing attribute {}.{} ({})",
                    old.descriptor, oa.descriptor, m
                ),
                format!("drops its table and all its history{twin}"),
            ));
            continue;
        };
        if oa.descriptor.snake_case() != na.descriptor.snake_case() {
            out.push(rename(
                "attribute",
                &format!("{}.{}", old.descriptor, oa.descriptor),
                &format!("{}.{}", new.descriptor, na.descriptor),
            ));
            continue;
        }
        if oa.value != na.value {
            out.push(rejected(
                ChangeKind::ChangeType {
                    anchor: old.mnemonic.clone(),
                    attribute: (*m).clone(),
                    from: value_text(oa),
                    to: value_text(na),
                },
                format!(
                    "attribute {}.{} changes from {} to {}",
                    old.descriptor,
                    oa.descriptor,
                    value_text(oa),
                    value_text(na)
                ),
                "existing tables are never altered. Add a new attribute with the new type, copy the data, \
                 and remove the old one with an explicit force"
                    .into(),
            ));
            continue;
        }
        if oa.kind != na.kind {
            let historized = na.kind == AttributeKind::Historized;
            out.push(forced(
                ChangeKind::ChangeHistorization {
                    target: Target::Attribute {
                        anchor: old.mnemonic.clone(),
                        attribute: (*m).clone(),
                    },
                    historized,
                },
                ForceKind::Historization,
                format!(
                    "attribute {}.{} becomes {}",
                    old.descriptor,
                    oa.descriptor,
                    if historized { "historized" } else { "static" }
                ),
                if historized {
                    "rewrites its table: existing values start at the time they were loaded".into()
                } else {
                    "rewrites its table and drops every closed interval, keeping only the current value".into()
                },
            ));
        }
        if oa.required != na.required {
            out.push(derived(
                ChangeKind::SetRequired {
                    anchor: old.mnemonic.clone(),
                    attribute: (*m).clone(),
                    required: na.required,
                },
                format!(
                    "attribute {}.{} becomes {}",
                    old.descriptor,
                    oa.descriptor,
                    if na.required { "required" } else { "optional" }
                ),
                "no data changes, only what writes accept. Existing instances may lack a required value",
            ));
        }
    }
}

fn tie_key(t: &Tie) -> String {
    t.descriptor.snake_case()
}

fn role_text(r: &seaorm_anchor_model::Role) -> String {
    let target = match &r.target {
        RoleTarget::Anchor(m) => format!("anchor {m}"),
        RoleTarget::Knot(m) => format!("knot {m}"),
    };
    format!(
        "{target}{}{}",
        r.name
            .as_ref()
            .map_or(String::new(), |n| format!(" named {n}")),
        if r.identifier { ", identifier" } else { "" }
    )
}

fn diff_ties(old: &AnchorModel, new: &AnchorModel, out: &mut Vec<Change>) {
    let o: BTreeMap<String, &Tie> = old.ties.iter().map(|t| (tie_key(t), t)).collect();
    let n: BTreeMap<String, &Tie> = new.ties.iter().map(|t| (tie_key(t), t)).collect();
    for (k, t) in &n {
        if !o.contains_key(k) {
            out.push(additive(
                ChangeKind::AddTie(k.clone()),
                format!("new tie {} with {} roles", t.descriptor, t.roles.len()),
            ));
        }
    }
    for (k, ot) in &o {
        let Some(nt) = n.get(k) else {
            out.push(forced(
                ChangeKind::RemoveTie(k.clone()),
                ForceKind::Drop,
                format!("removing tie {}", ot.descriptor),
                "drops the tie table and every link in it".into(),
            ));
            continue;
        };
        let (or, nr): (Vec<String>, Vec<String>) = (
            ot.roles.iter().map(role_text).collect(),
            nt.roles.iter().map(role_text).collect(),
        );
        if or != nr {
            out.push(rejected(
                ChangeKind::ChangeTie {
                    tie: k.clone(),
                    detail: format!("roles were [{}], now [{}]", or.join("; "), nr.join("; ")),
                },
                format!("tie {} changes its roles", ot.descriptor),
                format!(
                    "roles were [{}] and are now [{}]. Roles, their order and identifiers define the table, \
                     so add a new tie and remove the old one with an explicit force",
                    or.join("; "),
                    nr.join("; ")
                ),
            ));
            continue;
        }
        if ot.historized != nt.historized {
            out.push(forced(
                ChangeKind::ChangeHistorization {
                    target: Target::Tie(k.clone()),
                    historized: nt.historized,
                },
                ForceKind::Historization,
                format!(
                    "tie {} becomes {}",
                    ot.descriptor,
                    if nt.historized { "historized" } else { "static" }
                ),
                if nt.historized {
                    "rewrites its table: existing links start at the time they were loaded".into()
                } else {
                    "rewrites its table and drops every closed interval, keeping only the current links".into()
                },
            ));
        }
        for (i, (a, b)) in ot.roles.iter().zip(&nt.roles).enumerate() {
            if a.navigates != b.navigates {
                out.push(derived(
                    ChangeKind::SetNavigation {
                        tie: k.clone(),
                        role: i + 1,
                    },
                    format!(
                        "tie {} role {}: navigation {} becomes {}",
                        ot.descriptor,
                        i + 1,
                        a.navigates
                            .as_ref()
                            .map_or("none".to_owned(), ToString::to_string),
                        b.navigates
                            .as_ref()
                            .map_or("none".to_owned(), ToString::to_string)
                    ),
                    "only the generated views and functions change, so the columns that name the \
                     navigation are replaced",
                ));
            }
        }
    }
}
