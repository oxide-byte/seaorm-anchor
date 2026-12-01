use crate::plan::*;
use std::fmt::Write;

/// Words that cannot be used as a bare column or table name: Postgres' reserved keywords, and
/// the keywords that are allowed as a name only in some places (`position`, `timestamp`, `left`).
/// A generated name that matches is double-quoted, which is always valid.
const RESERVED: &[&str] = &[
    "all",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "authorization",
    "between",
    "bigint",
    "binary",
    "bit",
    "boolean",
    "both",
    "case",
    "cast",
    "char",
    "character",
    "check",
    "coalesce",
    "collate",
    "collation",
    "column",
    "concurrently",
    "constraint",
    "create",
    "cross",
    "current_catalog",
    "current_date",
    "current_role",
    "current_schema",
    "current_time",
    "current_timestamp",
    "current_user",
    "dec",
    "decimal",
    "default",
    "deferrable",
    "desc",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "exists",
    "extract",
    "false",
    "fetch",
    "float",
    "for",
    "foreign",
    "freeze",
    "from",
    "full",
    "grant",
    "greatest",
    "group",
    "grouping",
    "having",
    "ilike",
    "in",
    "initially",
    "inner",
    "inout",
    "int",
    "integer",
    "intersect",
    "interval",
    "into",
    "is",
    "isnull",
    "join",
    "lateral",
    "leading",
    "least",
    "left",
    "like",
    "limit",
    "localtime",
    "localtimestamp",
    "national",
    "natural",
    "nchar",
    "none",
    "normalize",
    "not",
    "notnull",
    "null",
    "nullif",
    "numeric",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "out",
    "outer",
    "overlaps",
    "overlay",
    "placing",
    "position",
    "precision",
    "primary",
    "real",
    "references",
    "returning",
    "right",
    "row",
    "select",
    "session_user",
    "setof",
    "similar",
    "smallint",
    "some",
    "substring",
    "symmetric",
    "system_user",
    "table",
    "tablesample",
    "then",
    "time",
    "timestamp",
    "to",
    "trailing",
    "treat",
    "trim",
    "true",
    "union",
    "unique",
    "user",
    "using",
    "values",
    "varchar",
    "variadic",
    "verbose",
    "when",
    "where",
    "window",
    "with",
];

/// A SQL string literal for any text.
///
/// Quotes are doubled. If the text has a backslash the literal is an escape string (`E'...'`)
/// with the backslashes doubled, so it means the same whether or not the server treats
/// backslashes in plain strings as escapes (`standard_conforming_strings`). Without that, a
/// `\'` in the text could end the literal early.
pub fn sql_literal(text: &str) -> String {
    let quoted = text.replace('\'', "''");
    if text.contains('\\') {
        format!("E'{}'", quoted.replace('\\', "\\\\"))
    } else {
        format!("'{quoted}'")
    }
}

/// An identifier, quoted only when it is a reserved word.
pub(crate) fn ident(name: &str) -> String {
    if RESERVED.contains(&name) {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    }
}

fn idents(names: &[String]) -> String {
    names
        .iter()
        .map(|n| ident(n))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Plan {
    fn qualified(&self, table: &str) -> String {
        format!("{}.{}", ident(&self.schema), ident(table))
    }

    /// The plan as separate SQL statements, each ending in `;`, in execution order.
    pub fn statements(&self) -> Vec<String> {
        let mut out = Vec::new();
        for e in &self.extensions {
            out.push(format!("create extension if not exists {};", ident(e)));
        }
        out.push(format!(
            "create schema if not exists {};",
            ident(&self.schema)
        ));
        for t in &self.tables {
            out.push(self.create_table(t));
            if !t.seed_rows.is_empty() {
                out.push(self.seed(t));
            }
            for i in &t.indexes {
                out.push(self.create_index(t, i));
            }
        }
        for r in &self.reads {
            out.push(self.create_view(r));
            out.push(self.create_pit_function(r));
            out.push(self.create_diff_function(r));
        }
        out
    }

    /// The statements that create the extensions and the schema.
    pub fn schema_statements(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .extensions
            .iter()
            .map(|e| format!("create extension if not exists {};", ident(e)))
            .collect();
        out.push(format!(
            "create schema if not exists {};",
            ident(&self.schema)
        ));
        out
    }

    /// The statements that create one table: the table, its seed rows and its indexes.
    ///
    /// # Panics
    /// If the plan has no table with this name.
    pub fn create_table_statements(&self, table: &str) -> Vec<String> {
        let t = self.table(table).expect("the plan has this table");
        let mut out = vec![self.create_table(t)];
        if !t.seed_rows.is_empty() {
            out.push(self.seed(t));
        }
        out.extend(t.indexes.iter().map(|i| self.create_index(t, i)));
        out
    }

    /// `drop table` for a table, which also drops its indexes and constraints.
    pub fn drop_table_statement(&self, table: &str) -> String {
        format!("drop table {};", self.qualified(table))
    }

    /// The statement that creates one index of a table.
    pub fn create_index_statement(&self, table: &Table, index: &Index) -> String {
        self.create_index(table, index)
    }

    /// `drop index` for an index.
    pub fn drop_index_statement(&self, index: &str) -> String {
        format!("drop index {};", self.qualified(index))
    }

    /// The statements that create the latest view and the functions of one anchor.
    ///
    /// # Panics
    /// If the plan has no read surface for this anchor table.
    pub fn create_read_statements(&self, anchor_table: &str) -> Vec<String> {
        let r = self
            .reads
            .iter()
            .find(|r| r.anchor_table == anchor_table)
            .expect("the plan has this anchor");
        vec![
            self.create_view(r),
            self.create_pit_function(r),
            self.create_diff_function(r),
        ]
    }

    /// The statements that drop the view and functions of one anchor, in dependency order.
    ///
    /// # Panics
    /// If the plan has no read surface for this anchor table.
    pub fn drop_read_statements(&self, anchor_table: &str) -> Vec<String> {
        let r = self
            .reads
            .iter()
            .find(|r| r.anchor_table == anchor_table)
            .expect("the plan has this anchor");
        vec![
            format!(
                "drop function {}(timestamptz, timestamptz);",
                self.qualified(&r.diff_function)
            ),
            format!(
                "drop function {}(timestamptz);",
                self.qualified(&r.pit_function)
            ),
            format!("drop view {};", self.qualified(&r.view)),
        ]
    }

    /// The plan as one SQL script: statements separated by a blank line, ending in a newline.
    pub fn to_sql(&self) -> String {
        self.statements().join("\n\n") + "\n"
    }

    fn create_table(&self, t: &Table) -> String {
        let mut lines: Vec<String> = Vec::new();
        for c in &t.columns {
            let mut l = format!("{} {}", ident(&c.name), c.ty);
            if c.identity {
                l += " generated always as identity";
            } else if !c.nullable {
                l += " not null";
            }
            if let Some(d) = &c.default {
                write!(l, " default {d}").unwrap();
            }
            lines.push(l);
        }
        let pk = &t.primary_key;
        let mut key = idents(&pk.columns);
        if let Some(range) = &pk.without_overlaps {
            write!(key, ", {} without overlaps", ident(range)).unwrap();
        }
        lines.push(format!(
            "constraint {} primary key ({key})",
            ident(&pk.name)
        ));
        for u in &t.uniques {
            lines.push(format!(
                "constraint {} unique ({})",
                ident(&u.name),
                idents(&u.columns)
            ));
        }
        for f in &t.foreign_keys {
            lines.push(format!(
                "constraint {} foreign key ({}) references {} ({})",
                ident(&f.name),
                ident(&f.column),
                self.qualified(&f.table),
                ident(&f.referenced_column)
            ));
        }
        for c in &t.checks {
            lines.push(format!(
                "constraint {} check ({})",
                ident(&c.name),
                c.expression
            ));
        }
        format!(
            "create table {} (\n    {}\n);",
            self.qualified(&t.name),
            lines.join(",\n    ")
        )
    }

    fn seed(&self, t: &Table) -> String {
        let cols: Vec<String> = t.columns.iter().map(|c| c.name.clone()).collect();
        let rows: Vec<String> = t
            .seed_rows
            .iter()
            .map(|r| format!("    ({})", r.join(", ")))
            .collect();
        format!(
            "insert into {} ({}) values\n{};",
            self.qualified(&t.name),
            idents(&cols),
            rows.join(",\n")
        )
    }

    fn create_index(&self, t: &Table, i: &Index) -> String {
        let mut s = format!(
            "create {}index {} on {} ({})",
            if i.unique { "unique " } else { "" },
            ident(&i.name),
            self.qualified(&t.name),
            idents(&i.columns)
        );
        if let Some(p) = &i.predicate {
            write!(s, " where {p}").unwrap();
        }
        s + ";"
    }
}

/// Which rows of a historized table a read selects.
#[derive(Clone, Copy)]
enum Mode {
    /// The open row.
    Latest,
    /// The row whose range contains parameter `$1`.
    At,
}

impl Plan {
    /// `select ... from anchor left join ...` for the latest state or state at `$1`.
    fn read_select(&self, r: &ReadSurface, mode: Mode, alias: &str) -> String {
        let mut select = vec![format!("{alias}.{}", ident(&r.key_column))];
        let mut joins = Vec::new();
        for (i, c) in r.columns.iter().enumerate() {
            let s = &c.source;
            let mut on = format!(
                "t{i}.{} = {alias}.{}",
                ident(&s.key_column),
                ident(&r.key_column)
            );
            if s.historized {
                let range = ident(&r.valid_time_column);
                match mode {
                    Mode::Latest => write!(on, " and upper_inf(t{i}.{range})").unwrap(),
                    Mode::At => write!(on, " and t{i}.{range} @> $1").unwrap(),
                }
            }
            joins.push(format!(
                "left join {} t{i} on {on}",
                self.qualified(&s.table)
            ));
            match &s.knot {
                None => select.push(format!(
                    "t{i}.{} as {}",
                    ident(&s.value_column),
                    ident(&c.name)
                )),
                Some(k) => {
                    joins.push(format!(
                        "left join {} k{i} on k{i}.{} = t{i}.{}",
                        self.qualified(&k.table),
                        ident(&k.key_column),
                        ident(&s.value_column)
                    ));
                    select.push(format!(
                        "k{i}.{} as {}",
                        ident(&k.value_column),
                        ident(&c.name)
                    ));
                }
            }
        }
        let mut sql = format!(
            "select {}\nfrom {} {alias}",
            select.join(",\n       "),
            self.qualified(&r.anchor_table)
        );
        for j in joins {
            write!(sql, "\n{j}").unwrap();
        }
        sql
    }

    fn columns_def(r: &ReadSurface) -> String {
        let mut cols = vec![format!("{} {}", ident(&r.key_column), r.key_type)];
        cols.extend(
            r.columns
                .iter()
                .map(|c| format!("{} {}", ident(&c.name), c.ty)),
        );
        cols.join(", ")
    }

    fn create_view(&self, r: &ReadSurface) -> String {
        format!(
            "create view {} as\n{};",
            self.qualified(&r.view),
            self.read_select(r, Mode::Latest, "a")
        )
    }

    fn create_pit_function(&self, r: &ReadSurface) -> String {
        format!(
            "create function {}(ts timestamptz)\nreturns table ({})\nlanguage sql stable as $$\n{}\n$$;",
            self.qualified(&r.pit_function),
            Self::columns_def(r),
            self.read_select(r, Mode::At, "a")
        )
    }

    fn create_diff_function(&self, r: &ReadSurface) -> String {
        let key = ident(&r.key_column);
        let mut returns = vec![format!("{key} {}", r.key_type)];
        let mut select = vec![format!("b.{key}")];
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for (c, (bn, an)) in r.columns.iter().zip(&r.diff_columns) {
            returns.push(format!("{} {}", ident(bn), c.ty));
            returns.push(format!("{} {}", ident(an), c.ty));
            select.push(format!("b.{}", ident(&c.name)));
            select.push(format!("a.{}", ident(&c.name)));
            let cast = if c.compare_as_text { "::text" } else { "" };
            before.push(format!("b.{}{cast}", ident(&c.name)));
            after.push(format!("a.{}{cast}", ident(&c.name)));
        }
        let filter = if before.is_empty() {
            "false".to_owned()
        } else {
            format!(
                "({}) is distinct from ({})",
                before.join(", "),
                after.join(", ")
            )
        };
        let pit = self.qualified(&r.pit_function);
        format!(
            "create function {}(t1 timestamptz, t2 timestamptz)\nreturns table ({})\nlanguage sql stable as $$\nselect {}\nfrom {pit}($1) b\njoin {pit}($2) a on a.{key} = b.{key}\nwhere {filter}\n$$;",
            self.qualified(&r.diff_function),
            returns.join(", "),
            select.join(", ")
        )
    }
}
