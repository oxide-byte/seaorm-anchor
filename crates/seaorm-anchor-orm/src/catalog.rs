use crate::error::{CatalogError, ReadError};
use crate::select::Select;
use seaorm_anchor_model::{Anchor, AnchorModel, NamingStrategy};
use seaorm_anchor_postgres::{Plan, ReadSurface, ReadType, plan};

/// The name of the key field of every entity.
pub const ID_FIELD: &str = "id";

/// A model prepared for reading: the validated model and its physical plan.
///
/// Build it once at startup and share it. Entities borrow from it.
#[derive(Clone, Debug)]
pub struct Catalog {
    model: AnchorModel,
    plan: Plan,
}

impl Catalog {
    /// Plan `model` with `strategy`. The strategy must be the one the database was created with.
    pub fn new(model: AnchorModel, strategy: impl NamingStrategy) -> Result<Self, CatalogError> {
        let plan = plan(&model, strategy)?;
        for anchor in &model.anchors {
            for a in &anchor.attributes {
                if a.descriptor.snake_case() == ID_FIELD {
                    return Err(CatalogError::ReservedField {
                        entity: anchor.descriptor.to_string(),
                        field: a.descriptor.to_string(),
                    });
                }
            }
        }
        Ok(Self { model, plan })
    }

    /// The model.
    pub fn model(&self) -> &AnchorModel {
        &self.model
    }

    /// The physical plan, for tooling. Application code does not need it.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Every tie, ordered by table name.
    pub fn ties(&self) -> Vec<crate::tie::Tie<'_>> {
        self.plan
            .ties
            .iter()
            .map(|surface| crate::tie::Tie::new(self, surface))
            .collect()
    }

    /// A tie by descriptor (`isHomePortOf`) or its snake_case form (`is_home_port_of`).
    pub fn tie(&self, name: &str) -> Result<crate::tie::Tie<'_>, ReadError> {
        self.ties()
            .into_iter()
            .find(|t| t.name() == name || t.surface.tie.snake_case() == name)
            .ok_or_else(|| ReadError::UnknownTie {
                name: name.to_owned(),
                known: self.ties().iter().map(|t| t.name().to_owned()).collect(),
            })
    }

    /// Every entity, in model order.
    pub fn entities(&self) -> Vec<Entity<'_>> {
        self.model
            .anchors
            .iter()
            .filter_map(|a| self.entity_of(a))
            .collect()
    }

    pub(crate) fn entity_by_mnemonic(
        &self,
        m: &seaorm_anchor_model::Mnemonic,
    ) -> Option<Entity<'_>> {
        let anchor = self.model.anchor(m)?;
        self.entity_of(anchor)
    }

    fn entity_of<'c>(&'c self, anchor: &'c Anchor) -> Option<Entity<'c>> {
        let surface = self
            .plan
            .reads
            .iter()
            .find(|r| r.anchor == anchor.mnemonic)?;
        Some(Entity {
            catalog: self,
            anchor,
            surface,
        })
    }

    /// The entity for an anchor, by descriptor (`Vessel`, `vessel`) or mnemonic (`VS`).
    pub fn entity(&self, name: &str) -> Result<Entity<'_>, ReadError> {
        let found = self.model.anchors.iter().find(|a| {
            a.descriptor.as_str() == name
                || a.descriptor.snake_case() == name
                || a.mnemonic.as_str().eq_ignore_ascii_case(name)
        });
        found
            .and_then(|a| self.entity_of(a))
            .ok_or_else(|| ReadError::UnknownEntity {
                name: name.to_owned(),
                known: self
                    .model
                    .anchors
                    .iter()
                    .map(|a| a.descriptor.to_string())
                    .collect(),
            })
    }
}

/// One logical entity: an anchor with its attributes as fields.
#[derive(Clone, Copy, Debug)]
pub struct Entity<'c> {
    catalog: &'c Catalog,
    anchor: &'c Anchor,
    pub(crate) surface: &'c ReadSurface,
}

/// A readable field of an entity.
#[derive(Clone, Copy, Debug)]
pub struct Field<'c> {
    /// Logical name.
    pub name: &'c str,
    /// What the field holds.
    pub read_type: &'c ReadType,
    /// Whether the field keeps history.
    pub historized: bool,
}

impl<'c> Entity<'c> {
    /// The entity name, the anchor's descriptor as written (`Vessel`).
    pub fn name(&self) -> &'c str {
        self.anchor.descriptor.as_str()
    }

    /// The anchor mnemonic (`VS`).
    pub fn mnemonic(&self) -> &'c str {
        self.anchor.mnemonic.as_str()
    }

    /// The fields: attributes by mnemonic, then to-one tie navigations (`home_port_id`).
    /// The key is the extra field [`ID_FIELD`].
    pub fn fields(&self) -> Vec<Field<'c>> {
        self.surface
            .columns
            .iter()
            .map(|c| Field {
                name: &c.name,
                read_type: &c.read_type,
                historized: c.source.historized,
            })
            .collect()
    }

    /// A field by logical name.
    pub fn field(&self, name: &str) -> Option<Field<'c>> {
        self.fields().into_iter().find(|f| f.name == name)
    }

    /// Start a query for every instance, latest state.
    pub fn find(&self) -> Select<'c> {
        Select::new(*self)
    }

    /// A query for the instance with this key.
    pub fn find_by_id(&self, id: i64) -> Select<'c> {
        self.find().filter(crate::Filter::eq(ID_FIELD, id))
    }

    pub(crate) fn catalog(&self) -> &'c Catalog {
        self.catalog
    }

    /// The key a knot stores for a label.
    pub(crate) fn knot_key(
        &self,
        knot: &seaorm_anchor_model::Mnemonic,
        label: &str,
    ) -> Option<i16> {
        self.catalog
            .model
            .knot(knot)?
            .values
            .iter()
            .find(|v| v.value == label)
            .map(|v| v.id)
    }

    /// The anchor mnemonic as a model type.
    pub(crate) fn anchor_mnemonic(&self) -> &'c seaorm_anchor_model::Mnemonic {
        &self.anchor.mnemonic
    }

    /// Navigations from this entity through binary ties, by name.
    pub fn navigations(&self) -> Vec<crate::navigate::Navigation<'c>> {
        crate::navigate::Navigation::of(*self)
    }

    /// A navigation by name (`home_port`, `trips`).
    pub fn navigation(&self, name: &str) -> Result<crate::navigate::Navigation<'c>, ReadError> {
        let all = self.navigations();
        all.iter()
            .find(|n| n.answers_to(name))
            .copied()
            .ok_or_else(|| ReadError::UnknownNavigation {
                entity: self.name().to_owned(),
                name: name.to_owned(),
                known: all.iter().map(|n| n.name().to_owned()).collect(),
            })
    }

    /// Start a write that creates an instance.
    pub fn insert(&self) -> crate::write::Insert<'c> {
        crate::write::Insert::new(*self)
    }

    /// Start a write that changes the instance with this key.
    pub fn update(&self, id: i64) -> crate::write::Update<'c> {
        crate::write::Update::new(*self, id)
    }

    /// Start a write that ends the instance's history at a point in time.
    pub fn close(&self, id: i64) -> crate::write::Close<'c> {
        crate::write::Close::new(*self, id)
    }

    /// Start a write that removes the instance and all its history.
    pub fn purge(&self, id: i64) -> crate::write::Purge<'c> {
        crate::write::Purge::new(*self, id)
    }

    pub(crate) fn schema(&self) -> &'c str {
        &self.catalog.plan.schema
    }

    /// The labels of a knot, in id order.
    pub(crate) fn catalog_knot(&self, knot: &seaorm_anchor_model::Mnemonic) -> Vec<String> {
        self.catalog
            .model
            .knot(knot)
            .map(|k| {
                let mut values: Vec<_> = k.values.iter().collect();
                values.sort_by_key(|v| v.id);
                values.into_iter().map(|v| v.value.clone()).collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn known_fields(&self) -> Vec<String> {
        let mut v = vec![ID_FIELD.to_owned()];
        v.extend(self.surface.columns.iter().map(|c| c.name.clone()));
        v
    }
}
