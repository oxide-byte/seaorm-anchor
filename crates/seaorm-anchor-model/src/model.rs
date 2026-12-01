use crate::anchor::{Anchor, AnchorBuilder};
use crate::attribute::{Attribute, AttributeValue, BuilderValue};
use crate::ident::{Descriptor, IdentError, Mnemonic};
use crate::knot::{Knot, KnotBuilder, KnotValue};
use crate::tie::{Role, RoleTarget, Tie, TieBuilder};
use crate::validate::{ValidationError, ValidationErrors};
use serde::{Deserialize, Serialize};

/// A complete, backend-agnostic description of a model.
///
/// Fields are public so the model can be inspected and deserialized, but only a model that
/// passed [`validate`](AnchorModel::validate) is meaningful. [`ModelBuilder::build`] validates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorModel {
    /// Name of the Postgres schema all generated objects live in.
    pub schema: Descriptor,
    /// A label for the model's revision. Not part of the [fingerprint](AnchorModel::fingerprint).
    pub version: u32,
    /// Knots.
    pub knots: Vec<Knot>,
    /// Anchors.
    pub anchors: Vec<Anchor>,
    /// Ties.
    pub ties: Vec<Tie>,
}

impl AnchorModel {
    /// Start building a model whose objects live in `schema`.
    pub fn builder(schema: &str) -> ModelBuilder {
        ModelBuilder {
            schema: schema.into(),
            version: 1,
            knots: vec![],
            anchors: vec![],
            ties: vec![],
        }
    }

    /// The model as pretty-printed JSON, the format of model snapshots (for example in the
    /// migration history and the command line tool).
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a model serializes")
    }

    /// Read a model from its JSON form and [`validate`](Self::validate) it.
    pub fn from_json(json: &str) -> Result<Self, ModelJsonError> {
        let model: Self =
            serde_json::from_str(json).map_err(|e| ModelJsonError::Parse(e.to_string()))?;
        model.validate().map_err(ModelJsonError::Invalid)?;
        Ok(model)
    }

    /// The anchor with this mnemonic.
    pub fn anchor(&self, mnemonic: &Mnemonic) -> Option<&Anchor> {
        self.anchors.iter().find(|a| &a.mnemonic == mnemonic)
    }

    /// The knot with this mnemonic.
    pub fn knot(&self, mnemonic: &Mnemonic) -> Option<&Knot> {
        self.knots.iter().find(|k| &k.mnemonic == mnemonic)
    }
}

/// Why a model could not be read from JSON.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModelJsonError {
    /// The text is not a model: malformed JSON, a wrong field, an invalid name.
    #[error("not a model: {0}")]
    Parse(String),
    /// The model was read but breaks the model rules.
    #[error("invalid model: {0}")]
    Invalid(ValidationErrors),
}

/// Builder for an [`AnchorModel`].
#[derive(Clone, Debug)]
pub struct ModelBuilder {
    schema: String,
    version: u32,
    knots: Vec<KnotBuilder>,
    anchors: Vec<AnchorBuilder>,
    ties: Vec<TieBuilder>,
}

impl ModelBuilder {
    /// Set the model version label (default 1).
    pub fn version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    /// Add a knot.
    pub fn knot(mut self, knot: KnotBuilder) -> Self {
        self.knots.push(knot);
        self
    }

    /// Add an anchor.
    pub fn anchor(mut self, anchor: AnchorBuilder) -> Self {
        self.anchors.push(anchor);
        self
    }

    /// Add a tie.
    pub fn tie(mut self, tie: TieBuilder) -> Self {
        self.ties.push(tie);
        self
    }

    /// Convert and validate. Returns every problem found, not just the first.
    pub fn build(self) -> Result<AnchorModel, ValidationErrors> {
        let mut errs = Vec::new();
        let mut conv = Conv { errs: &mut errs };

        let schema = conv.descriptor("model", &self.schema);
        let knots: Vec<Option<Knot>> = self.knots.iter().map(|k| conv.knot(k)).collect();
        let anchors: Vec<Option<Anchor>> = self.anchors.iter().map(|a| conv.anchor(a)).collect();
        let ties: Vec<Option<Tie>> = self.ties.iter().map(|t| conv.tie(t)).collect();

        let (Some(schema), Some(knots), Some(anchors), Some(ties)) = (
            schema,
            knots.into_iter().collect::<Option<Vec<_>>>(),
            anchors.into_iter().collect::<Option<Vec<_>>>(),
            ties.into_iter().collect::<Option<Vec<_>>>(),
        ) else {
            return Err(ValidationErrors(errs));
        };
        let model = AnchorModel {
            schema,
            version: self.version,
            knots,
            anchors,
            ties,
        };
        match model.validate() {
            Ok(()) if errs.is_empty() => Ok(model),
            Ok(()) => Err(ValidationErrors(errs)),
            Err(ValidationErrors(more)) => {
                errs.extend(more);
                Err(ValidationErrors(errs))
            }
        }
    }
}

struct Conv<'a> {
    errs: &'a mut Vec<ValidationError>,
}

impl Conv<'_> {
    fn check<T>(&mut self, at: &str, value: &str, r: Result<T, IdentError>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(source) => {
                self.errs.push(ValidationError::InvalidIdentifier {
                    at: at.into(),
                    value: value.into(),
                    source,
                });
                None
            }
        }
    }

    fn mnemonic(&mut self, at: &str, s: &str) -> Option<Mnemonic> {
        self.check(at, s, Mnemonic::new(s))
    }

    fn descriptor(&mut self, at: &str, s: &str) -> Option<Descriptor> {
        self.check(at, s, Descriptor::new(s))
    }

    fn knot(&mut self, b: &KnotBuilder) -> Option<Knot> {
        let at = format!("knot {}", b.descriptor);
        let mnemonic = self.mnemonic(&at, &b.mnemonic);
        let descriptor = self.descriptor(&at, &b.descriptor);
        let values = b
            .values
            .iter()
            .map(|(id, v)| KnotValue {
                id: *id,
                value: v.clone(),
            })
            .collect();
        Some(Knot {
            mnemonic: mnemonic?,
            descriptor: descriptor?,
            values,
        })
    }

    fn anchor(&mut self, b: &AnchorBuilder) -> Option<Anchor> {
        let at = format!("anchor {}", b.descriptor);
        let mnemonic = self.mnemonic(&at, &b.mnemonic);
        let descriptor = self.descriptor(&at, &b.descriptor);
        let attributes: Vec<Option<Attribute>> = b
            .attributes
            .iter()
            .map(|a| {
                let at = format!("anchor {} attribute {}", b.descriptor, a.descriptor);
                let m = self.mnemonic(&at, &a.mnemonic);
                let d = self.descriptor(&at, &a.descriptor);
                let value = match &a.value {
                    BuilderValue::Data(t) => Some(AttributeValue::Data(t.clone())),
                    BuilderValue::Knot(k) => self.mnemonic(&at, k).map(AttributeValue::Knot),
                };
                Some(Attribute {
                    mnemonic: m?,
                    descriptor: d?,
                    kind: a.kind,
                    value: value?,
                    required: a.required,
                })
            })
            .collect();
        let attributes = attributes.into_iter().collect::<Option<Vec<_>>>();
        Some(Anchor {
            mnemonic: mnemonic?,
            descriptor: descriptor?,
            attributes: attributes?,
        })
    }

    fn tie(&mut self, b: &TieBuilder) -> Option<Tie> {
        let at = format!("tie {}", b.descriptor);
        let descriptor = self.descriptor(&at, &b.descriptor);
        let roles: Vec<Option<Role>> = b
            .roles
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let at = format!("tie {} role {}", b.descriptor, i + 1);
                let m = self.mnemonic(&at, &r.target);
                let name = r.name.as_deref().map(|n| self.descriptor(&at, n));
                let navigates = r.navigates.as_deref().map(|n| self.descriptor(&at, n));
                let m = m?;
                Some(Role {
                    target: if r.knot {
                        RoleTarget::Knot(m)
                    } else {
                        RoleTarget::Anchor(m)
                    },
                    name: match name {
                        Some(n) => Some(n?),
                        None => None,
                    },
                    identifier: r.identifier,
                    navigates: match navigates {
                        Some(n) => Some(n?),
                        None => None,
                    },
                })
            })
            .collect();
        let roles = roles.into_iter().collect::<Option<Vec<_>>>();
        Some(Tie {
            descriptor: descriptor?,
            historized: b.historized,
            roles: roles?,
        })
    }
}
