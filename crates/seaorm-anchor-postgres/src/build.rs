use crate::plan::*;
use crate::types::*;
use seaorm_anchor_model::{
    Anchor, AnchorModel, Attribute, AttributeKind, AttributeValue, Knot, Namer, NamingErrors,
    NamingStrategy, RoleTarget, Tie, ValidationErrors,
};

/// Why a plan could not be built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanError {
    /// The model is not valid.
    #[error("invalid model: {0}")]
    Model(ValidationErrors),
    /// Two model objects would get the same physical name.
    #[error("{0}")]
    Naming(NamingErrors),
    /// A generated constraint or index name is used twice.
    #[error("{0}")]
    Clash(NameClash),
    /// A custom type contains characters that cannot be part of a type name.
    #[error("{at}: custom type {ty:?} contains characters that are not allowed in a type name")]
    UnsafeType {
        /// Where the type is used.
        at: String,
        /// The offending text.
        ty: String,
    },
}

const OPEN: &str = "upper_inf(valid_during)";

/// Build the physical plan for `model` using `strategy` for names.
///
/// The output depends only on the model's content, not on declaration order: knots and
/// anchors are ordered by mnemonic, attributes by mnemonic within their anchor and ties by
/// table name.
pub fn plan(model: &AnchorModel, strategy: impl NamingStrategy) -> Result<Plan, PlanError> {
    model.validate().map_err(PlanError::Model)?;
    let namer = Namer::new(model, strategy).map_err(PlanError::Naming)?;
    let b = Builder {
        model,
        namer: &namer,
    };

    let mut tables = Vec::new();
    let mut knots: Vec<&Knot> = model.knots.iter().collect();
    knots.sort_by(|a, b| a.mnemonic.cmp(&b.mnemonic));
    for k in knots {
        tables.push(b.knot(k));
    }
    let mut sorted_anchors: Vec<&Anchor> = model.anchors.iter().collect();
    sorted_anchors.sort_by(|a, b| a.mnemonic.cmp(&b.mnemonic));
    for &a in &sorted_anchors {
        tables.push(b.anchor(a));
        let mut attrs: Vec<&Attribute> = a.attributes.iter().collect();
        attrs.sort_by(|x, y| x.mnemonic.cmp(&y.mnemonic));
        for at in attrs {
            tables.push(b.attribute(a, at)?);
        }
    }
    let mut ties: Vec<Table> = model.ties.iter().map(|t| b.tie(t)).collect();
    ties.sort_by(|a, b| a.name.cmp(&b.name));
    tables.extend(ties);

    let mut tie_surfaces: Vec<TieSurface> = model.ties.iter().map(|t| b.tie_surface(t)).collect();
    tie_surfaces.sort_by(|a, b| a.table.cmp(&b.table));
    let reads = sorted_anchors.iter().map(|a| b.read_surface(a)).collect();
    let temporal = tables
        .iter()
        .any(|t| t.primary_key.without_overlaps.is_some());
    let plan = Plan {
        schema: model.schema.snake_case(),
        extensions: if temporal {
            vec!["btree_gist".into()]
        } else {
            vec![]
        },
        tables,
        reads,
        ties: tie_surfaces,
    };
    plan.check_names()
        .into_iter()
        .next()
        .map_or(Ok(plan), |clash| Err(PlanError::Clash(clash)))
}

struct Builder<'a, S> {
    model: &'a AnchorModel,
    namer: &'a Namer<'a, S>,
}

fn col(name: &str, ty: &str) -> Column {
    Column {
        name: name.into(),
        ty: ty.into(),
        nullable: false,
        identity: false,
        default: None,
    }
}

impl<S: NamingStrategy> Builder<'_, S> {
    fn metadata(&self) -> Vec<Column> {
        let [batch, source, loaded_at] = self.namer.metadata_columns();
        vec![
            Column {
                nullable: true,
                ..col(batch, "bigint")
            },
            Column {
                nullable: true,
                ..col(source, "text")
            },
            Column {
                default: Some("now()".into()),
                ..col(loaded_at, "timestamptz")
            },
        ]
    }

    fn valid_check(&self, table: &str) -> Check {
        let c = self.namer.valid_time_column();
        Check {
            name: self.namer.check_constraint(table, "valid"),
            expression: format!("not isempty({c}) and not lower_inf({c})"),
        }
    }

    fn fk(&self, table: &str, column: &str, target: &str, target_col: &str) -> ForeignKey {
        ForeignKey {
            name: self.namer.foreign_key(table, column),
            column: column.into(),
            table: target.into(),
            referenced_column: target_col.into(),
        }
    }

    fn index(&self, table: &str, column: &str, partial: bool) -> Index {
        Index {
            name: self.namer.index(table, &[column]),
            columns: vec![column.into()],
            unique: false,
            predicate: partial.then(|| OPEN.into()),
        }
    }

    fn knot(&self, k: &Knot) -> Table {
        let name = self.namer.knot_table(k);
        let key = self.namer.knot_key(k);
        let value = self.namer.value_column();
        let mut seeds: Vec<_> = k.values.iter().collect();
        seeds.sort_by_key(|v| v.id);
        Table {
            kind: TableKind::Knot,
            columns: vec![col(&key, KNOT_KEY_TYPE), col(&value, "text")],
            primary_key: PrimaryKey {
                name: self.namer.primary_key(&name),
                columns: vec![key],
                without_overlaps: None,
            },
            uniques: vec![Unique {
                name: self.namer.unique(&name, "value"),
                columns: vec![value],
            }],
            foreign_keys: vec![],
            checks: vec![],
            indexes: vec![],
            seed_rows: seeds
                .iter()
                .map(|v| vec![v.id.to_string(), quote_literal(&v.value)])
                .collect(),
            name,
        }
    }

    fn anchor(&self, a: &Anchor) -> Table {
        let name = self.namer.anchor_table(a);
        let key = self.namer.anchor_key(a);
        let mut columns = vec![Column {
            identity: true,
            ..col(&key, ANCHOR_KEY_TYPE)
        }];
        columns.extend(self.metadata());
        Table {
            kind: TableKind::Anchor,
            columns,
            primary_key: PrimaryKey {
                name: self.namer.primary_key(&name),
                columns: vec![key],
                without_overlaps: None,
            },
            uniques: vec![],
            foreign_keys: vec![],
            checks: vec![],
            indexes: vec![],
            seed_rows: vec![],
            name,
        }
    }

    fn attribute(&self, a: &Anchor, at: &Attribute) -> Result<Table, PlanError> {
        let name = self.namer.attribute_table(a, at);
        let key = self.namer.anchor_key(a);
        let historized = at.kind == AttributeKind::Historized;
        let valid = self.namer.valid_time_column();

        let mut columns = vec![col(&key, ANCHOR_KEY_TYPE)];
        let mut foreign_keys = vec![self.fk(&name, &key, &self.namer.anchor_table(a), &key)];
        let mut indexes = Vec::new();
        match &at.value {
            AttributeValue::Data(ty) => {
                if let seaorm_anchor_model::DataType::Custom(t) = ty
                    && !custom_type_is_safe(t.trim())
                {
                    return Err(PlanError::UnsafeType {
                        at: format!("anchor {} attribute {}", a.descriptor, at.descriptor),
                        ty: t.clone(),
                    });
                }
                let value = self.namer.value_column();
                columns.push(col(&value, &pg_type(ty)));
                if is_indexable(ty) {
                    indexes.push(self.index(&name, &value, historized));
                }
            }
            AttributeValue::Knot(m) => {
                let knot = self.model.knot(m).expect("validated model");
                let kkey = self.namer.knot_key(knot);
                columns.push(col(&kkey, KNOT_KEY_TYPE));
                foreign_keys.push(self.fk(&name, &kkey, &self.namer.knot_table(knot), &kkey));
                indexes.push(self.index(&name, &kkey, historized));
            }
        }

        let mut checks = vec![];
        let primary_key = if historized {
            columns.push(col(&valid, VALID_TIME_TYPE));
            checks.push(self.valid_check(&name));
            indexes.insert(0, self.open_index(&name, std::slice::from_ref(&key)));
            PrimaryKey {
                name: self.namer.primary_key(&name),
                columns: vec![key],
                without_overlaps: Some(valid),
            }
        } else {
            PrimaryKey {
                name: self.namer.primary_key(&name),
                columns: vec![key],
                without_overlaps: None,
            }
        };
        columns.extend(self.metadata());
        Ok(Table {
            kind: TableKind::Attribute,
            columns,
            primary_key,
            uniques: vec![],
            foreign_keys,
            checks,
            indexes,
            seed_rows: vec![],
            name,
        })
    }

    fn tie_surface(&self, tie: &Tie) -> TieSurface {
        TieSurface {
            tie: tie.descriptor.clone(),
            table: self.namer.tie_table(tie),
            historized: tie.historized,
            valid_time_column: self.namer.valid_time_column(),
            roles: tie
                .roles
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let target = match &r.target {
                        RoleTarget::Anchor(m) => {
                            self.model.anchor(m).map(|a| a.descriptor.snake_case())
                        }
                        RoleTarget::Knot(m) => {
                            self.model.knot(m).map(|k| k.descriptor.snake_case())
                        }
                    };
                    TieRoleSurface {
                        name: r.name.as_ref().map_or_else(
                            || target.expect("validated model"),
                            seaorm_anchor_model::Descriptor::snake_case,
                        ),
                        column: self.namer.role_column(tie, i),
                        target: r.target.clone(),
                        identifier: r.identifier,
                        navigates: r.navigates.clone(),
                    }
                })
                .collect(),
        }
    }

    /// Latest view and functions of an anchor: attributes by mnemonic, then to-one ties.
    fn read_surface(&self, a: &Anchor) -> ReadSurface {
        let key = self.namer.anchor_key(a);
        let mut columns = Vec::new();

        let mut attrs: Vec<&Attribute> = a.attributes.iter().collect();
        attrs.sort_by(|x, y| x.mnemonic.cmp(&y.mnemonic));
        for at in attrs {
            let table = self.namer.attribute_table(a, at);
            let (ty, read_type, value_column, knot) = match &at.value {
                AttributeValue::Data(ty) => (
                    pg_type(ty),
                    ReadType::Data(ty.clone()),
                    self.namer.value_column(),
                    None,
                ),
                AttributeValue::Knot(m) => {
                    let k = self.model.knot(m).expect("validated model");
                    (
                        "text".to_owned(),
                        ReadType::Knot(m.clone()),
                        self.namer.knot_key(k),
                        Some(KnotLookup {
                            table: self.namer.knot_table(k),
                            key_column: self.namer.knot_key(k),
                            value_column: self.namer.value_column(),
                        }),
                    )
                }
            };
            let compare_as_text = matches!(
                &at.value,
                AttributeValue::Data(seaorm_anchor_model::DataType::Custom(_))
            );
            columns.push(ReadColumn {
                compare_as_text,
                required: at.required,
                name: self.namer.attribute_column(at),
                ty,
                read_type,
                source: ReadSource {
                    table,
                    key_column: key.clone(),
                    value_column,
                    historized: at.kind == AttributeKind::Historized,
                    knot,
                },
            });
        }

        // A navigation is a column only if it is to-one: this anchor's role is the tie's
        // only identifier, so each anchor row has at most one partner.
        let mut navs: Vec<(String, ReadColumn)> = Vec::new();
        for tie in &self.model.ties {
            if tie.roles.len() != 2 {
                continue;
            }
            for (i, role) in tie.roles.iter().enumerate() {
                let (RoleTarget::Anchor(m), Some(nav)) = (&role.target, &role.navigates) else {
                    continue;
                };
                let other = &tie.roles[1 - i];
                if m != &a.mnemonic || !role.identifier || other.identifier {
                    continue;
                }
                let table = self.namer.tie_table(tie);
                navs.push((
                    table.clone(),
                    ReadColumn {
                        compare_as_text: false,
                        required: false,
                        read_type: ReadType::Reference(other.target.clone()),
                        name: self.namer.navigation_column(nav),
                        ty: match other.target {
                            RoleTarget::Anchor(_) => ANCHOR_KEY_TYPE,
                            RoleTarget::Knot(_) => KNOT_KEY_TYPE,
                        }
                        .into(),
                        source: ReadSource {
                            table,
                            key_column: self.namer.role_column(tie, i),
                            value_column: self.namer.role_column(tie, 1 - i),
                            historized: tie.historized,
                            knot: None,
                        },
                    },
                ));
            }
        }
        navs.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.name.cmp(&y.1.name)));
        columns.extend(navs.into_iter().map(|(_, c)| c));

        let diff_columns = columns
            .iter()
            .map(|c| {
                (
                    self.namer.before_column(&c.name),
                    self.namer.after_column(&c.name),
                )
            })
            .collect();
        ReadSurface {
            anchor: a.mnemonic.clone(),
            anchor_table: self.namer.anchor_table(a),
            key_type: ANCHOR_KEY_TYPE.into(),
            view: self.namer.latest_view(a),
            pit_function: self.namer.point_in_time_function(a),
            diff_function: self.namer.difference_function(a),
            valid_time_column: self.namer.valid_time_column(),
            key_column: key,
            columns,
            diff_columns,
        }
    }

    /// At most one open row per key.
    fn open_index(&self, table: &str, columns: &[String]) -> Index {
        Index {
            name: self.namer.unique(table, "open"),
            columns: columns.to_vec(),
            unique: true,
            predicate: Some(OPEN.into()),
        }
    }

    fn tie(&self, tie: &Tie) -> Table {
        let name = self.namer.tie_table(tie);
        let valid = self.namer.valid_time_column();
        let mut columns = Vec::new();
        let mut foreign_keys = Vec::new();
        let mut key_columns = Vec::new();
        let mut all_columns = Vec::new();
        for (i, role) in tie.roles.iter().enumerate() {
            let column = self.namer.role_column(tie, i);
            let (ty, target, target_key) = match &role.target {
                RoleTarget::Anchor(m) => {
                    let a = self.model.anchor(m).expect("validated model");
                    (
                        ANCHOR_KEY_TYPE,
                        self.namer.anchor_table(a),
                        self.namer.anchor_key(a),
                    )
                }
                RoleTarget::Knot(m) => {
                    let k = self.model.knot(m).expect("validated model");
                    (
                        KNOT_KEY_TYPE,
                        self.namer.knot_table(k),
                        self.namer.knot_key(k),
                    )
                }
            };
            columns.push(col(&column, ty));
            foreign_keys.push(self.fk(&name, &column, &target, &target_key));
            if role.identifier {
                key_columns.push(column.clone());
            }
            all_columns.push(column);
        }

        let mut checks = vec![];
        let mut indexes = vec![];
        if tie.historized {
            columns.push(col(&valid, VALID_TIME_TYPE));
            checks.push(self.valid_check(&name));
            indexes.push(self.open_index(&name, &key_columns));
        }
        // Lookups by a role the primary key does not lead with.
        for c in &all_columns {
            if Some(c) != key_columns.first() {
                indexes.push(self.index(&name, c, tie.historized));
            }
        }
        columns.extend(self.metadata());
        Table {
            kind: TableKind::Tie,
            columns,
            primary_key: PrimaryKey {
                name: self.namer.primary_key(&name),
                columns: key_columns,
                without_overlaps: tie.historized.then_some(valid),
            },
            uniques: vec![],
            foreign_keys,
            checks,
            indexes,
            seed_rows: vec![],
            name,
        }
    }
}

/// A single-quoted SQL string literal.
pub(crate) fn quote_literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
