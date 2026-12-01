use crate::datatype::DataType;
use crate::ident::{IdentError, Mnemonic};
use crate::model::AnchorModel;
use crate::tie::RoleTarget;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// One reason a model is invalid.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ValidationError {
    /// A mnemonic or descriptor is malformed.
    #[error("{at}: invalid name {value:?}: {source}")]
    InvalidIdentifier {
        /// Where the name appears.
        at: String,
        /// The offending text.
        value: String,
        /// What is wrong with it.
        source: IdentError,
    },
    /// The model has no anchors.
    #[error("the model has no anchors")]
    NoAnchors,
    /// Two anchors or knots share a mnemonic. Anchors and knots share one namespace
    /// because the mnemonic prefixes physical table names.
    #[error("mnemonic {mnemonic} is used by both {first} and {second}")]
    DuplicateMnemonic {
        /// The shared mnemonic.
        mnemonic: Mnemonic,
        /// First holder.
        first: String,
        /// Second holder.
        second: String,
    },
    /// Two objects of the same kind have descriptors that become the same `snake_case` name.
    #[error("{scope}: descriptors {first:?} and {second:?} both become {snake:?}")]
    DuplicateDescriptor {
        /// Where the clash happens (`anchors`, `knots`, `ties`, `anchor Vessel attributes`).
        scope: String,
        /// First descriptor, as written.
        first: String,
        /// Second descriptor, as written.
        second: String,
        /// The shared `snake_case` form.
        snake: String,
    },
    /// Two attributes of one anchor share a mnemonic.
    #[error("anchor {anchor}: attribute mnemonic {mnemonic} is used more than once")]
    DuplicateAttributeMnemonic {
        /// The anchor descriptor.
        anchor: String,
        /// The repeated mnemonic.
        mnemonic: Mnemonic,
    },
    /// An attribute or role refers to a knot that does not exist.
    #[error("{at}: no knot with mnemonic {knot}")]
    UnknownKnot {
        /// Where the reference appears.
        at: String,
        /// The unresolved mnemonic.
        knot: Mnemonic,
    },
    /// A role refers to an anchor that does not exist.
    #[error("{at}: no anchor with mnemonic {anchor}")]
    UnknownAnchor {
        /// Where the reference appears.
        at: String,
        /// The unresolved mnemonic.
        anchor: Mnemonic,
    },
    /// A knot has no values.
    #[error("knot {knot}: a knot needs at least one value")]
    EmptyKnot {
        /// The knot descriptor.
        knot: String,
    },
    /// Two values of a knot share an id.
    #[error("knot {knot}: id {id} is used more than once")]
    DuplicateKnotId {
        /// The knot descriptor.
        knot: String,
        /// The repeated id.
        id: i16,
    },
    /// Two values of a knot are equal.
    #[error("knot {knot}: value {value:?} appears more than once")]
    DuplicateKnotValue {
        /// The knot descriptor.
        knot: String,
        /// The repeated value.
        value: String,
    },
    /// A knot value contains a NUL character, which Postgres text cannot hold.
    #[error("knot {knot}: the value {value:?} contains a NUL character")]
    InvalidKnotValue {
        /// The knot descriptor.
        knot: String,
        /// The offending value.
        value: String,
    },
    /// A decimal's precision or scale is out of range.
    #[error("{at}: invalid decimal: {reason}")]
    InvalidDecimal {
        /// Where the type appears.
        at: String,
        /// What is wrong.
        reason: &'static str,
    },
    /// A custom type has an empty name.
    #[error("{at}: a custom type needs a name")]
    EmptyCustomType {
        /// Where the type appears.
        at: String,
    },
    /// A tie has fewer than two roles.
    #[error("tie {tie}: a tie needs at least two roles, found {roles}")]
    TieTooFewRoles {
        /// The tie descriptor.
        tie: String,
        /// How many roles it has.
        roles: usize,
    },
    /// A tie has no identifier role.
    #[error("tie {tie}: at least one role must be an identifier")]
    TieNoIdentifier {
        /// The tie descriptor.
        tie: String,
    },
    /// A tie is identified by knot roles only.
    #[error(
        "tie {tie}: at least one identifier role must be an anchor, knots alone cannot identify a tie"
    )]
    TieKnotOnlyIdentifier {
        /// The tie descriptor.
        tie: String,
    },
    /// The same anchor or knot plays several roles without role names.
    #[error("tie {tie}: {target} plays more than one role, every such role needs a name")]
    AmbiguousRole {
        /// The tie descriptor.
        tie: String,
        /// The repeated target.
        target: Mnemonic,
    },
    /// Two roles of a tie have the same name.
    #[error("tie {tie}: role name {name:?} is used more than once")]
    DuplicateRoleName {
        /// The tie descriptor.
        tie: String,
        /// The repeated role name.
        name: String,
    },
    /// A navigation was declared on a knot role.
    #[error("tie {tie}: navigation {name:?} is on a knot role, only anchor roles can navigate")]
    NavigationOnKnotRole {
        /// The tie descriptor.
        tie: String,
        /// The navigation name.
        name: String,
    },
    /// Two navigations on one anchor, or a navigation and an attribute, share a name.
    #[error("anchor {anchor}: {name:?} is used both as {first} and as {second}")]
    NavigationClash {
        /// The anchor descriptor.
        anchor: String,
        /// The clashing `snake_case` name.
        name: String,
        /// First use.
        first: String,
        /// Second use.
        second: String,
    },
}

/// Every problem found while validating a model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationErrors(pub Vec<ValidationError>);

impl ValidationErrors {
    /// The individual errors.
    pub fn errors(&self) -> &[ValidationError] {
        &self.0
    }
}

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid model ({} problem{}):",
            self.0.len(),
            if self.0.len() == 1 { "" } else { "s" }
        )?;
        for e in &self.0 {
            write!(f, "\n  - {e}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationErrors {}

impl IntoIterator for ValidationErrors {
    type Item = ValidationError;
    type IntoIter = std::vec::IntoIter<ValidationError>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

fn check_type(at: &str, ty: &DataType, errs: &mut Vec<ValidationError>) {
    match ty {
        DataType::Decimal { precision, scale } => {
            let reason = match (precision, scale) {
                (Some(0 | 39..), _) => Some("precision must be 1 to 38"),
                (None, Some(_)) => Some("a scale needs a precision"),
                (Some(p), Some(s)) if s > p => Some("scale cannot exceed precision"),
                _ => None,
            };
            if let Some(reason) = reason {
                errs.push(ValidationError::InvalidDecimal {
                    at: at.into(),
                    reason,
                });
            }
        }
        DataType::Custom(s) if s.trim().is_empty() => {
            errs.push(ValidationError::EmptyCustomType { at: at.into() });
        }
        _ => {}
    }
}

/// Report names that become equal after `snake_case` conversion.
fn check_unique<'a>(
    scope: &str,
    names: impl Iterator<Item = &'a crate::ident::Descriptor>,
    errs: &mut Vec<ValidationError>,
) {
    let mut seen: HashMap<String, &str> = HashMap::new();
    for d in names {
        let snake = d.snake_case();
        if let Some(first) = seen.insert(snake.clone(), d.as_str()) {
            errs.push(ValidationError::DuplicateDescriptor {
                scope: scope.into(),
                first: first.into(),
                second: d.to_string(),
                snake,
            });
        }
    }
}

impl AnchorModel {
    /// Check every rule and return all violations.
    ///
    /// Rules: at least one anchor; unique mnemonics across anchors and knots; unique
    /// attribute mnemonics and unique `snake_case` descriptors per scope; knot and anchor
    /// references resolve; knots have unique ids and values; decimals and custom types are
    /// well formed; ties have at least two roles, at least one identifier, an anchor among
    /// the identifiers, role names where a target repeats, and navigations only on anchor
    /// roles that do not clash with attributes or each other.
    pub fn validate(&self) -> Result<(), ValidationErrors> {
        let mut errs = Vec::new();

        if self.anchors.is_empty() {
            errs.push(ValidationError::NoAnchors);
        }

        // Anchors and knots share the mnemonic namespace.
        let mut holders: HashMap<&Mnemonic, String> = HashMap::new();
        let all = self
            .anchors
            .iter()
            .map(|a| (&a.mnemonic, format!("anchor {}", a.descriptor)))
            .chain(
                self.knots
                    .iter()
                    .map(|k| (&k.mnemonic, format!("knot {}", k.descriptor))),
            );
        for (m, who) in all {
            if let Some(first) = holders.insert(m, who.clone()) {
                errs.push(ValidationError::DuplicateMnemonic {
                    mnemonic: m.clone(),
                    first,
                    second: who,
                });
            }
        }

        check_unique(
            "anchors",
            self.anchors.iter().map(|a| &a.descriptor),
            &mut errs,
        );
        check_unique("knots", self.knots.iter().map(|k| &k.descriptor), &mut errs);
        check_unique("ties", self.ties.iter().map(|t| &t.descriptor), &mut errs);

        for a in &self.anchors {
            let mut mnemonics = HashSet::new();
            for at in &a.attributes {
                if !mnemonics.insert(&at.mnemonic) {
                    errs.push(ValidationError::DuplicateAttributeMnemonic {
                        anchor: a.descriptor.to_string(),
                        mnemonic: at.mnemonic.clone(),
                    });
                }
                let place = format!("anchor {} attribute {}", a.descriptor, at.descriptor);
                match &at.value {
                    crate::AttributeValue::Data(t) => check_type(&place, t, &mut errs),
                    crate::AttributeValue::Knot(k) => {
                        if self.knot(k).is_none() {
                            errs.push(ValidationError::UnknownKnot {
                                at: place,
                                knot: k.clone(),
                            });
                        }
                    }
                }
            }
            check_unique(
                &format!("anchor {} attributes", a.descriptor),
                a.attributes.iter().map(|x| &x.descriptor),
                &mut errs,
            );
        }

        for k in &self.knots {
            let name = k.descriptor.to_string();
            if k.values.is_empty() {
                errs.push(ValidationError::EmptyKnot { knot: name.clone() });
            }
            let (mut ids, mut values) = (HashSet::new(), HashSet::new());
            for v in &k.values {
                if !ids.insert(v.id) {
                    errs.push(ValidationError::DuplicateKnotId {
                        knot: name.clone(),
                        id: v.id,
                    });
                }
                if v.value.contains('\0') {
                    errs.push(ValidationError::InvalidKnotValue {
                        knot: name.clone(),
                        value: v.value.clone(),
                    });
                }
                if !values.insert(v.value.as_str()) {
                    errs.push(ValidationError::DuplicateKnotValue {
                        knot: name.clone(),
                        value: v.value.clone(),
                    });
                }
            }
        }

        // Navigations per anchor: snake name -> what uses it.
        let mut used: HashMap<(&Mnemonic, String), String> = HashMap::new();
        for a in &self.anchors {
            for at in &a.attributes {
                used.insert(
                    (&a.mnemonic, at.descriptor.snake_case()),
                    format!("attribute {}", at.descriptor),
                );
            }
        }

        for t in &self.ties {
            let tie = t.descriptor.to_string();
            if t.roles.len() < 2 {
                errs.push(ValidationError::TieTooFewRoles {
                    tie: tie.clone(),
                    roles: t.roles.len(),
                });
            }
            let identifiers: Vec<_> = t.roles.iter().filter(|r| r.identifier).collect();
            if identifiers.is_empty() {
                errs.push(ValidationError::TieNoIdentifier { tie: tie.clone() });
            } else if !identifiers
                .iter()
                .any(|r| matches!(r.target, RoleTarget::Anchor(_)))
            {
                errs.push(ValidationError::TieKnotOnlyIdentifier { tie: tie.clone() });
            }

            for (i, r) in t.roles.iter().enumerate() {
                let place = format!("tie {tie} role {}", i + 1);
                match &r.target {
                    RoleTarget::Anchor(m) if self.anchor(m).is_none() => {
                        errs.push(ValidationError::UnknownAnchor {
                            at: place.clone(),
                            anchor: m.clone(),
                        });
                    }
                    RoleTarget::Knot(m) if self.knot(m).is_none() => {
                        errs.push(ValidationError::UnknownKnot {
                            at: place.clone(),
                            knot: m.clone(),
                        });
                    }
                    _ => {}
                }
                if let Some(nav) = &r.navigates {
                    match &r.target {
                        RoleTarget::Knot(_) => errs.push(ValidationError::NavigationOnKnotRole {
                            tie: tie.clone(),
                            name: nav.to_string(),
                        }),
                        RoleTarget::Anchor(m) => {
                            let snake = nav.snake_case();
                            let this = format!("navigation {nav} of tie {tie}");
                            if let Some(first) = used.insert((m, snake.clone()), this.clone()) {
                                let anchor = self
                                    .anchor(m)
                                    .map_or(m.to_string(), |a| a.descriptor.to_string());
                                errs.push(ValidationError::NavigationClash {
                                    anchor,
                                    name: snake,
                                    first,
                                    second: this,
                                });
                            }
                        }
                    }
                }
            }

            let mut by_target: HashMap<&RoleTarget, Vec<_>> = HashMap::new();
            for r in &t.roles {
                by_target.entry(&r.target).or_default().push(r);
            }
            let mut repeated: Vec<_> = by_target.iter().filter(|(_, rs)| rs.len() > 1).collect();
            repeated.sort_by_key(|(target, _)| target.mnemonic());
            for (target, rs) in repeated {
                if rs.iter().any(|r| r.name.is_none()) {
                    errs.push(ValidationError::AmbiguousRole {
                        tie: tie.clone(),
                        target: target.mnemonic().clone(),
                    });
                }
            }
            let mut names = HashSet::new();
            for n in t.roles.iter().filter_map(|r| r.name.as_ref()) {
                if !names.insert(n.snake_case()) {
                    errs.push(ValidationError::DuplicateRoleName {
                        tie: tie.clone(),
                        name: n.to_string(),
                    });
                }
            }
        }

        if errs.is_empty() {
            Ok(())
        } else {
            Err(ValidationErrors(errs))
        }
    }
}
