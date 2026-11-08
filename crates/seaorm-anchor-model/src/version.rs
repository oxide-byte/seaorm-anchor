use crate::model::AnchorModel;
use std::fmt;

use sha2::{Digest, Sha256};

/// Bump when the canonical encoding changes, so old and new fingerprints never compare equal.
const FORMAT: &str = "seaorm-anchor-model/1";

/// A stable hash of a model's structure, used to detect that two models differ.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    /// SHA-256 of `bytes`.
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// The raw SHA-256 bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lower-case hex.
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({})", self.to_hex())
    }
}

fn text(s: &str) -> String {
    format!("{}:{s}", s.len())
}

impl AnchorModel {
    /// The canonical text the [fingerprint](Self::fingerprint) is computed from.
    ///
    /// Independent of declaration order of anchors, attributes, knots, knot values and ties.
    /// Role order is significant. The `version` label is not included.
    pub fn canonical_form(&self) -> String {
        let mut out = format!("{FORMAT}\nschema {}\n", self.schema);

        let mut knots: Vec<_> = self.knots.iter().collect();
        knots.sort_by(|a, b| a.mnemonic.cmp(&b.mnemonic));
        for k in knots {
            out += &format!("knot {} {}\n", k.mnemonic, k.descriptor);
            let mut values: Vec<_> = k.values.iter().collect();
            values.sort_by_key(|v| v.id);
            for v in values {
                out += &format!("  value {} {}\n", v.id, text(&v.value));
            }
        }

        let mut anchors: Vec<_> = self.anchors.iter().collect();
        anchors.sort_by(|a, b| a.mnemonic.cmp(&b.mnemonic));
        for a in anchors {
            out += &format!("anchor {} {}\n", a.mnemonic, a.descriptor);
            let mut attrs: Vec<_> = a.attributes.iter().collect();
            attrs.sort_by(|x, y| x.mnemonic.cmp(&y.mnemonic));
            for at in attrs {
                let kind = match at.kind {
                    crate::AttributeKind::Static => "static",
                    crate::AttributeKind::Historized => "historized",
                };
                let value = match &at.value {
                    crate::AttributeValue::Data(t) => t.canonical(),
                    crate::AttributeValue::Knot(k) => format!("knot {k}"),
                };
                let req = if at.required { "required" } else { "optional" };
                out += &format!(
                    "  attr {} {} {kind} {req} {value}\n",
                    at.mnemonic, at.descriptor
                );
            }
        }

        let mut ties: Vec<_> = self.ties.iter().collect();
        ties.sort_by(|a, b| a.descriptor.cmp(&b.descriptor));
        for t in ties {
            let h = if t.historized { "historized" } else { "static" };
            out += &format!("tie {} {h}\n", t.descriptor);
            for r in &t.roles {
                let (kind, m) = match &r.target {
                    crate::RoleTarget::Anchor(m) => ("anchor", m),
                    crate::RoleTarget::Knot(m) => ("knot", m),
                };
                let name = r.name.as_ref().map_or("-".to_owned(), |n| n.to_string());
                let nav = r
                    .navigates
                    .as_ref()
                    .map_or("-".to_owned(), |n| n.to_string());
                let id = if r.identifier { "id" } else { "-" };
                out += &format!("  role {kind} {m} {name} {id} {nav}\n");
            }
        }
        out
    }

    /// A stable hash of the model's structure (SHA-256 of [`canonical_form`](Self::canonical_form)).
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint(Sha256::digest(self.canonical_form().as_bytes()).into())
    }
}
