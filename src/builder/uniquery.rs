//! Input traits for Uniquery's builders and operation nodes.

use uniquery::{
    builder as build,
    compiler::{CompiledQuery, DialectKind},
    node::{self, OperationNode, SqlValue},
};

use crate::interface::{
    CompileError, Deletable, Dialect, IndexCreatable, IndexDroppable, Insertable,
    MaterializedViewRefreshable, Mergeable, SchemaCreatable, SchemaDroppable, Searchable,
    SqlTarget, Sqlable, Statement, TableAlterable, TableCreatable, TableDroppable, TypeAlterable,
    TypeCreatable, TypeDroppable, Updatable, Value, ViewCreatable, ViewDroppable,
};

// -------------------- Conversions --------------------

impl TryFrom<SqlValue> for Value {
    type Error = CompileError;

    fn try_from(value: SqlValue) -> Result<Self, CompileError> {
        Ok(match value {
            SqlValue::Null => Value::Null(None),
            SqlValue::Bool(v) => Value::Bool(v),
            SqlValue::Int(v) => Value::Int(v),
            SqlValue::UInt(v) => Value::UInt(v),
            SqlValue::Float(v) => Value::Float(v),
            SqlValue::Text(v) => Value::Text(v),
            SqlValue::Bytes(v) => Value::Bytes(v),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Decimal(v) => Value::Decimal(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Uuid(v) => Value::Uuid(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Json(v) => Value::Json(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Date(v) => Value::Date(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Time(v) => Value::Time(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::Timestamp(v) => Value::Timestamp(v.to_string()),
            #[cfg(feature = "uniquery-types")]
            SqlValue::TimestampTz(v) => {
                Value::TimestampTz(v.format("%Y-%m-%d %H:%M:%S%.f+00:00").to_string())
            }
            // `SqlValue` is non-exhaustive.
            other => {
                return Err(CompileError::new(format!(
                    "unsupported Uniquery value: {other:?}"
                )));
            }
        })
    }
}

impl TryFrom<CompiledQuery> for Statement {
    type Error = CompileError;

    fn try_from(query: CompiledQuery) -> Result<Self, CompileError> {
        let parameters = query
            .parameters
            .into_iter()
            .map(Value::try_from)
            .collect::<Result<_, _>>()?;
        Ok(Statement::new(query.sql, parameters))
    }
}

// -------------------- Compilation --------------------

/// Compiles a tree with the Uniquery dialect that matches `T`.
fn compile<T: SqlTarget>(node: impl Into<OperationNode>) -> Result<Statement, CompileError> {
    let dialect = match T::DIALECT {
        Dialect::MySql => DialectKind::Mysql,
        Dialect::Postgres => DialectKind::Postgres,
        Dialect::Sqlite => DialectKind::Sqlite,
        Dialect::Other => {
            return Err(CompileError::new(
                "Uniquery has no compiler for this target's dialect",
            ));
        }
    };
    // Owned, so that the bound values are moved and not cloned.
    dialect
        .compile_owned(node)
        .map_err(|error| CompileError::new(error.to_string()))?
        .try_into()
}

macro_rules! inputs {
    ($Input:ident: $($source:ty),+ $(,)?) => {$(
        impl<T: SqlTarget> $Input<T> for $source {
            fn into_compiled(self) -> Result<Statement, CompileError> {
                compile::<T>(self)
            }
        }
    )+};
}

// -------------------- Builder Inputs --------------------

inputs!(Searchable: build::Select, node::SelectQueryNode);
inputs!(Insertable: build::Insert, node::InsertQueryNode);
inputs!(Updatable: build::Update, node::UpdateQueryNode);
inputs!(Deletable: build::Delete, node::DeleteQueryNode);
inputs!(Mergeable: build::Merge, node::MergeQueryNode);
// `uniquery::sql` yields an `Expr`, which is how raw fragments are written.
inputs!(Sqlable: node::RawNode, build::Expr);
inputs!(TableCreatable: build::CreateTable, node::CreateTableNode);
inputs!(TableDroppable: build::DropTable, node::DropTableNode);
inputs!(TableAlterable: build::AlterTable, node::AlterTableNode);
inputs!(IndexCreatable: build::CreateIndex, node::CreateIndexNode);
inputs!(IndexDroppable: build::DropIndex, node::DropIndexNode);
inputs!(ViewCreatable: build::CreateView, node::CreateViewNode);
inputs!(ViewDroppable: build::DropView, node::DropViewNode);
inputs!(
    MaterializedViewRefreshable: build::RefreshMaterializedView,
    node::RefreshMaterializedViewNode
);
inputs!(SchemaCreatable: build::CreateSchema, node::CreateSchemaNode);
inputs!(SchemaDroppable: build::DropSchema, node::DropSchemaNode);
inputs!(TypeCreatable: build::CreateType, node::CreateTypeNode);
inputs!(TypeDroppable: build::DropType, node::DropTypeNode);
inputs!(TypeAlterable: build::AlterTypeStatement, node::AlterTypeNode);

// -------------------- Tests --------------------

#[cfg(test)]
mod tests {
    use uniquery::Insert;

    use crate::interface::{Insertable, MySql, Postgres};

    #[test]
    fn clauses_that_the_database_does_not_have_are_rejected() {
        let insert = || {
            Insert::into("users")
                .columns("name")
                .values("Ada")
                .returning("id")
        };

        assert!(Insertable::<Postgres>::into_compiled(insert()).is_ok());

        let error = Insertable::<MySql>::into_compiled(insert()).unwrap_err();
        let message = "RETURNING is not supported by MySQL";
        assert!(error.to_string().contains(message), "{error}");
    }
}
