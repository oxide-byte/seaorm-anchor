use crate::plan::*;
use std::fmt::Write;

/// Words Postgres reserves. A generated name that matches is double-quoted.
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
    "both",
    "case",
    "cast",
    "check",
    "collate",
    "column",
    "constraint",
    "create",
    "current_catalog",
    "current_date",
    "current_role",
    "current_time",
    "current_timestamp",
    "current_user",
    "default",
    "deferrable",
    "desc",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "false",
    "fetch",
    "for",
    "foreign",
    "from",
    "grant",
    "group",
    "having",
    "in",
    "initially",
    "intersect",
    "into",
    "lateral",
    "leading",
    "limit",
    "localtime",
    "localtimestamp",
    "not",
    "null",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "placing",
    "primary",
    "references",
    "returning",
    "select",
    "session_user",
    "some",
    "symmetric",
    "system_user",
    "table",
    "then",
    "to",
    "trailing",
    "true",
    "union",
    "unique",
    "user",
    "using",
    "variadic",
    "when",
    "where",
    "window",
    "with",
];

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
        out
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
