use crate::value::Value;

/// Comparison operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `=`
    Eq,
    /// `<>`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Lte,
    /// `>`
    Gt,
    /// `>=`
    Gte,
}

/// A condition on logical fields. Field names are checked when the query is built.
///
/// The entity key is the field `id`. A knotted field is compared with its text label.
///
/// Comparisons follow SQL: an instance with no stored value for a field matches neither
/// `eq("f", x)` nor `ne("f", x)`, nor their [`negate`](Filter::negate)d forms. To include
/// instances without a value, add `or(Filter::is_null("f"))`.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    /// `field <op> value`.
    Cmp(String, Op, Value),
    /// `field in (values)`. An empty list matches nothing.
    In(String, Vec<Value>),
    /// The field has no stored value.
    IsNull(String),
    /// The field has a stored value.
    IsNotNull(String),
    /// `field like pattern`, for text fields.
    Like(String, String),
    /// All conditions hold.
    And(Vec<Filter>),
    /// At least one condition holds.
    Or(Vec<Filter>),
    /// The condition does not hold.
    Not(Box<Filter>),
}

impl Filter {
    fn cmp(field: &str, op: Op, v: impl Into<Value>) -> Self {
        Self::Cmp(field.to_owned(), op, v.into())
    }

    /// `field = value`
    pub fn eq(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Eq, v)
    }
    /// `field <> value`
    pub fn ne(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Ne, v)
    }
    /// `field < value`
    pub fn lt(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Lt, v)
    }
    /// `field <= value`
    pub fn lte(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Lte, v)
    }
    /// `field > value`
    pub fn gt(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Gt, v)
    }
    /// `field >= value`
    pub fn gte(field: &str, v: impl Into<Value>) -> Self {
        Self::cmp(field, Op::Gte, v)
    }
    /// `field >= low and field <= high`
    pub fn between(field: &str, low: impl Into<Value>, high: impl Into<Value>) -> Self {
        Self::gte(field, low).and(Self::lte(field, high))
    }
    /// `field in (values)`
    pub fn is_in<V: Into<Value>>(field: &str, values: impl IntoIterator<Item = V>) -> Self {
        Self::In(
            field.to_owned(),
            values.into_iter().map(Into::into).collect(),
        )
    }
    /// The field has no stored value.
    pub fn is_null(field: &str) -> Self {
        Self::IsNull(field.to_owned())
    }
    /// The field has a stored value.
    pub fn is_not_null(field: &str) -> Self {
        Self::IsNotNull(field.to_owned())
    }
    /// `field like pattern`
    pub fn like(field: &str, pattern: &str) -> Self {
        Self::Like(field.to_owned(), pattern.to_owned())
    }

    /// Both conditions hold.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match self {
            Self::And(mut all) => {
                all.push(other);
                Self::And(all)
            }
            first => Self::And(vec![first, other]),
        }
    }

    /// Either condition holds.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match self {
            Self::Or(mut any) => {
                any.push(other);
                Self::Or(any)
            }
            first => Self::Or(vec![first, other]),
        }
    }

    /// The condition does not hold.
    #[must_use]
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }

    /// Every field name the condition mentions.
    pub(crate) fn fields<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Cmp(f, ..)
            | Self::In(f, _)
            | Self::IsNull(f)
            | Self::IsNotNull(f)
            | Self::Like(f, _) => out.push(f),
            Self::And(all) | Self::Or(all) => all.iter().for_each(|c| c.fields(out)),
            Self::Not(c) => c.fields(out),
        }
    }
}
