//! Shared Diesel Async execution, parameter binding and row mapping.

use diesel::backend::Backend;
use diesel_dynamic_schema::dynamic_value::{DynamicRow as DieselDynamicRow, NamedField};
use uniquery::compiler::SqlCompiler;

use crate::{DatabaseValue, DynamicRow, ErrorKind, adapters::common::AdapterError};

/// Errors returned by the Diesel Async adapters.
#[derive(Debug, thiserror::Error)]
pub enum DieselError {
    /// The pool could not be built or a connection could not be acquired.
    #[error("Diesel pool error: {0}")]
    Pool(String),
    /// An error from Diesel while running or decoding a query.
    #[error("Diesel query error: {0}")]
    Query(#[from] diesel::result::Error),
    /// Uniquery could not compile the operation node into SQL.
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] uniquery::compiler::CompileError),
    /// An operation, statement shape or value is not supported by this adapter.
    #[error("unsupported Diesel operation: {0}")]
    UnsupportedValue(String),
}

impl DieselError {
    /// Maps this error onto a backend-neutral [`ErrorKind`].
    ///
    /// # Examples
    ///
    /// ```
    /// use unidatabase::ErrorKind;
    /// use unidatabase::adapters::diesel::DieselError;
    ///
    /// assert_eq!(DieselError::Pool("closed".into()).kind(), ErrorKind::Connection);
    /// assert_eq!(
    ///     DieselError::UnsupportedValue("arrays".into()).kind(),
    ///     ErrorKind::Unsupported,
    /// );
    /// ```
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Pool(_) => ErrorKind::Connection,
            Self::Query(diesel::result::Error::DeserializationError(_)) => ErrorKind::Decode,
            Self::Query(diesel::result::Error::SerializationError(_)) => ErrorKind::Bind,
            Self::Query(_) => ErrorKind::Execute,
            Self::Compile(_) => ErrorKind::Compile,
            Self::UnsupportedValue(_) => ErrorKind::Unsupported,
        }
    }
}

impl AdapterError for DieselError {
    fn unsupported(message: impl Into<String>) -> Self {
        Self::UnsupportedValue(message.into())
    }
}

/// Diesel dynamic row with nullable named fields.
pub(crate) type RawDynamicRow = DieselDynamicRow<NamedField<Option<DatabaseValue>>>;

/// Converts a Diesel dynamic row into an owned Unidatabase row.
pub(crate) fn map_row(row: RawDynamicRow) -> DynamicRow {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());

    for field in &row {
        columns.push(crate::ColumnInfo {
            name: field.name.clone(),
            type_name: None,
            nullable: None,
        });
        values.push(field.value.clone().unwrap_or(DatabaseValue::Null));
    }

    DynamicRow::new(columns, values)
}

/// Backend-specific error and dialect configuration shared by Diesel adapters.
pub(crate) trait DieselBackend: Backend + Sized {
    /// Error type exposed by the adapter.
    type Error: AdapterError + std::error::Error + Send + Sync + 'static;
    /// Uniquery dialect used to compile operations for this backend.
    type Dialect: SqlCompiler + Default;

    /// Builds the adapter error for a pool acquisition failure.
    fn pool_error(message: String) -> Self::Error;

    /// Builds the adapter error for a Diesel query failure.
    fn query_error(error: diesel::result::Error) -> Self::Error;
}

/// Generates the concrete execution primitives for one Diesel backend.
///
/// `sql_query(...).into_boxed::<$db>()` is only usable with a concrete backend
/// type because Diesel's `QueryFragment` implementation for boxed queries is
/// reserved for backends that implement its private specialization trait. The
/// macro is therefore expanded inside each backend module, while all shared
/// compilation, parameter conversion and row mapping stays in this module.
macro_rules! diesel_ops {
    (
        backend: $db:ty,
        error: $error:ty,
        dialect: $dialect:ty,
        null_sql: $null_sql:ty,
        null_value: $null_value:ty,
        null_expr: $null_expr:expr,
        last_insert_sql: $last_insert_sql:expr $(,)?
    ) => {
        async fn search_on<C>(
            connection: &mut C,
            node: ::uniquery::node::query::SelectQueryNode,
        ) -> ::core::result::Result<Vec<$crate::DynamicRow>, $error>
        where
            C: ::diesel_async::AsyncConnectionCore<Backend = $db> + Send,
        {
            use ::diesel_async::RunQueryDsl as _;

            let compiled = $crate::adapters::common::compile_dialect::<$dialect, $error>(node)?;
            let params = $crate::adapters::common::database_params::<$error>(compiled.parameters)?;
            let mut query = ::diesel::sql_query(compiled.sql).into_boxed::<$db>();
            for param in params {
                query = match param {
                    $crate::adapters::common::DatabaseParam::Null => {
                        query.bind::<$null_sql, $null_value>($null_expr)
                    }
                    $crate::adapters::common::DatabaseParam::Bool(value) => {
                        query.bind::<::diesel::sql_types::Bool, bool>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Int(value) => {
                        query.bind::<::diesel::sql_types::BigInt, i64>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Float(value) => {
                        query.bind::<::diesel::sql_types::Double, f64>(value)
                    }
                    $crate::adapters::common::DatabaseParam::String(value) => {
                        query.bind::<::diesel::sql_types::Text, String>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Bytes(value) => {
                        query.bind::<::diesel::sql_types::Binary, Vec<u8>>(value)
                    }
                };
            }

            let rows: Vec<$crate::adapters::diesel::common::RawDynamicRow> = query
                .load(connection)
                .await
                .map_err(<$db as $crate::adapters::diesel::common::DieselBackend>::query_error)?;
            Ok(rows
                .into_iter()
                .map($crate::adapters::diesel::common::map_row)
                .collect())
        }

        async fn last_insert_id_on<C>(
            connection: &mut C,
        ) -> ::core::result::Result<Option<i64>, $error>
        where
            C: ::diesel_async::AsyncConnectionCore<Backend = $db> + Send,
        {
            use ::diesel_async::RunQueryDsl as _;

            match $last_insert_sql {
                Some(sql) => {
                    let rows: Vec<$crate::adapters::diesel::common::RawDynamicRow> =
                        ::diesel::sql_query(sql).load(connection).await.map_err(
                            <$db as $crate::adapters::diesel::common::DieselBackend>::query_error,
                        )?;
                    Ok(rows.iter().flat_map(|row| row).find_map(|field| {
                        match field.value.as_ref() {
                            Some($crate::DatabaseValue::Int(id)) => Some(*id),
                            _ => None,
                        }
                    }))
                }
                None => Ok(None),
            }
        }

        async fn execute_on<C>(
            connection: &mut C,
            node: ::uniquery::node::OperationNode,
            want_insert_id: bool,
        ) -> ::core::result::Result<$crate::adapters::common::ExecOutcome, $error>
        where
            C: ::diesel_async::AsyncConnectionCore<Backend = $db> + Send,
        {
            use ::diesel_async::RunQueryDsl as _;

            let compiled = $crate::adapters::common::compile_dialect::<$dialect, $error>(node)?;
            let params = $crate::adapters::common::database_params::<$error>(compiled.parameters)?;
            let mut query = ::diesel::sql_query(compiled.sql).into_boxed::<$db>();
            for param in params {
                query = match param {
                    $crate::adapters::common::DatabaseParam::Null => {
                        query.bind::<$null_sql, $null_value>($null_expr)
                    }
                    $crate::adapters::common::DatabaseParam::Bool(value) => {
                        query.bind::<::diesel::sql_types::Bool, bool>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Int(value) => {
                        query.bind::<::diesel::sql_types::BigInt, i64>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Float(value) => {
                        query.bind::<::diesel::sql_types::Double, f64>(value)
                    }
                    $crate::adapters::common::DatabaseParam::String(value) => {
                        query.bind::<::diesel::sql_types::Text, String>(value)
                    }
                    $crate::adapters::common::DatabaseParam::Bytes(value) => {
                        query.bind::<::diesel::sql_types::Binary, Vec<u8>>(value)
                    }
                };
            }

            let rows_affected =
                query.execute(connection).await.map_err(
                    <$db as $crate::adapters::diesel::common::DieselBackend>::query_error,
                )? as u64;
            let last_insert_id = if want_insert_id && rows_affected > 0 {
                last_insert_id_on(connection).await?
            } else {
                None
            };

            Ok($crate::adapters::common::ExecOutcome {
                rows_affected,
                last_insert_id,
            })
        }

        async fn execute_raw_on<C>(
            connection: &mut C,
            sql: &str,
        ) -> ::core::result::Result<u64, $error>
        where
            C: ::diesel_async::AsyncConnectionCore<Backend = $db> + Send,
        {
            use ::diesel_async::RunQueryDsl as _;

            ::diesel::sql_query(sql)
                .execute(connection)
                .await
                .map(|rows| rows as u64)
                .map_err(<$db as $crate::adapters::diesel::common::DieselBackend>::query_error)
        }
    };
}

pub(crate) use diesel_ops;
