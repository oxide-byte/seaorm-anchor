//! Navigation from an entity to the partners of a binary tie.
use crate::catalog::Entity;
use crate::error::ReadError;
use crate::row::Row;
use crate::select::{Owners, RelatedScope, Select};
use crate::tie::{Link, Tie, Unlink};
use sea_orm::ConnectionTrait;
use seaorm_anchor_model::RoleTarget;
use std::collections::HashMap;

/// A way to get from an entity to its partners through a binary tie, declared by the
/// `navigates` option of a role (`home_port` on `Vessel`, `home_fleet` on `Harbour`).
///
/// It is *to-one* when the entity's role is the tie's only identifier, as a vessel's home
/// port: each instance has at most one partner at a time. Otherwise it is *to-many*.
#[derive(Clone, Copy, Debug)]
pub struct Navigation<'c> {
    entity: Entity<'c>,
    tie: Tie<'c>,
    this: usize,
    other: usize,
    partner: Entity<'c>,
}

impl<'c> Navigation<'c> {
    pub(crate) fn of(entity: Entity<'c>) -> Vec<Self> {
        let catalog = entity.catalog();
        let mut out = Vec::new();
        for tie in catalog.ties() {
            let roles = &tie.surface.roles;
            if roles.len() != 2 {
                continue;
            }
            for this in 0..2 {
                let other = 1 - this;
                let (RoleTarget::Anchor(me), Some(_), RoleTarget::Anchor(theirs)) = (
                    &roles[this].target,
                    &roles[this].navigates,
                    &roles[other].target,
                ) else {
                    continue;
                };
                if me != entity.anchor_mnemonic() {
                    continue;
                }
                if let Some(partner) = catalog.entity_by_mnemonic(theirs) {
                    out.push(Self {
                        entity,
                        tie,
                        this,
                        other,
                        partner,
                    });
                }
            }
        }
        out.sort_by_key(Navigation::name);
        out
    }

    /// The navigation name as declared (`home_port`).
    pub fn name(&self) -> &'c str {
        self.tie.surface.roles[self.this]
            .navigates
            .as_ref()
            .map(seaorm_anchor_model::Descriptor::as_str)
            .expect("a navigation has a name")
    }

    pub(crate) fn answers_to(&self, name: &str) -> bool {
        self.name() == name
            || self.tie.surface.roles[self.this]
                .navigates
                .as_ref()
                .is_some_and(|d| d.snake_case() == name)
    }

    /// The entity this navigation starts from.
    pub fn entity(&self) -> Entity<'c> {
        self.entity
    }

    /// The entity the navigation leads to.
    pub fn partner(&self) -> Entity<'c> {
        self.partner
    }

    /// The tie behind the navigation.
    pub fn tie(&self) -> Tie<'c> {
        self.tie
    }

    /// Whether each instance has at most one partner at a time.
    pub fn is_to_one(&self) -> bool {
        let roles = &self.tie.surface.roles;
        roles[self.this].identifier && !roles[self.other].identifier
    }

    fn scope(&self, owners: Owners) -> RelatedScope {
        let s = self.tie.surface;
        RelatedScope {
            table: s.table.clone(),
            owner_column: s.roles[self.this].column.clone(),
            partner_column: s.roles[self.other].column.clone(),
            historized: s.historized,
            valid_column: s.valid_time_column.clone(),
            owners,
        }
    }

    /// The partners of one instance, as a query over the partner entity. It takes filters,
    /// ordering, paging and field selection like any other, and follows the current links
    /// unless [`Select::linked_at`] says otherwise.
    pub fn find_related(&self, id: i64) -> Select<'c> {
        self.partner.find().related(self.scope(Owners::One(id)))
    }

    /// Link an instance to a partner. For a to-one navigation this replaces its current
    /// partner from the start instant on.
    pub fn link(&self, id: i64, partner: i64) -> Link<'c> {
        let r = &self.tie.surface.roles;
        self.tie
            .link()
            .role(&r[self.this].name, id)
            .role(&r[self.other].name, partner)
    }

    /// End the link between an instance and a partner at the start instant.
    pub fn unlink(&self, id: i64, partner: i64) -> Unlink<'c> {
        let r = &self.tie.surface.roles;
        self.tie
            .unlink()
            .role(&r[self.this].name, id)
            .role(&r[self.other].name, partner)
    }
}

impl<'c> Select<'c> {
    /// Load the partners of every matching instance with one more query, however many
    /// instances there are (no N+1). Returns each instance with its partners.
    pub fn with_related(self, navigation: &Navigation<'c>) -> WithRelated<'c> {
        WithRelated {
            main: self,
            navigation: *navigation,
            fields: None,
        }
    }
}

/// A query for instances together with their partners. See [`Select::with_related`].
#[derive(Clone, Debug)]
pub struct WithRelated<'c> {
    main: Select<'c>,
    navigation: Navigation<'c>,
    fields: Option<Vec<String>>,
}

impl WithRelated<'_> {
    /// Select only these fields of the partners.
    #[must_use]
    pub fn select_related<'f>(mut self, fields: impl IntoIterator<Item = &'f str>) -> Self {
        self.fields = Some(fields.into_iter().map(str::to_owned).collect());
        self
    }

    /// Run both queries. Partners come ordered by key.
    pub async fn all(&self, db: &impl ConnectionTrait) -> Result<Vec<(Row, Vec<Row>)>, ReadError> {
        let rows = self.main.all(db).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids = rows.iter().map(Row::id).collect();
        let mut partners = self
            .navigation
            .partner
            .find()
            .related(self.navigation.scope(Owners::Many(ids)))
            .linked_like(&self.main);
        if let Some(f) = &self.fields {
            partners = partners.select(f.iter().map(String::as_str));
        }
        let mut by_owner: HashMap<i64, Vec<Row>> = HashMap::new();
        for (owner, row) in partners.all_through(db).await? {
            by_owner.entry(owner).or_default().push(row);
        }
        Ok(rows
            .into_iter()
            .map(|r| {
                let related = by_owner.remove(&r.id()).unwrap_or_default();
                (r, related)
            })
            .collect())
    }
}
