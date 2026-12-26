//! SQL text together with the values bound to it.

use crate::interface::Value;

/// A compiled SQL statement.
///
/// Every capability of an SQL target accepts anything that converts into a
/// `Statement`: a string, a `(sql, parameters)` pair or the output of an
/// input's `compile_for` method.
///
/// The text is sent as written. Placeholders follow the database (`$1` for
/// PostgreSQL, `?` for MySQL, either for SQLite). Never build the text from
/// untrusted input; bind such data as parameters.
///
/// # Examples
///
/// ```
/// use unidatabase::{Statement, params};
///
/// let plain = Statement::from("SELECT * FROM users");
/// assert!(plain.parameters.is_empty());
///
/// let bound = Statement::from(("SELECT * FROM users WHERE id = $1", params![7_i64]));
/// assert_eq!(bound, Statement::new("SELECT * FROM users WHERE id = $1", params![7_i64]));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The SQL text.
    pub sql: String,
    /// Values for the placeholders, in placeholder order.
    pub parameters: Vec<Value>,
}

impl Statement {
    /// Creates a statement from text and parameters.
    pub fn new(sql: impl Into<String>, parameters: Vec<Value>) -> Self {
        Self {
            sql: sql.into(),
            parameters,
        }
    }
}

impl From<&str> for Statement {
    fn from(sql: &str) -> Self {
        Self::new(sql, Vec::new())
    }
}

impl From<String> for Statement {
    fn from(sql: String) -> Self {
        Self::new(sql, Vec::new())
    }
}

impl<S: Into<String>> From<(S, Vec<Value>)> for Statement {
    fn from((sql, parameters): (S, Vec<Value>)) -> Self {
        Self::new(sql, parameters)
    }
}
