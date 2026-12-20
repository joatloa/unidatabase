pub mod query;
pub mod schema;

use async_trait::async_trait;
use diesel::{
    sql_query,
    sql_types::{BigInt, Binary, Bool, Double, Nullable, Text},
    sqlite::{Sqlite, SqliteConnection},
};
use diesel_async::{
    AsyncConnection, RunQueryDsl,
    pooled_connection::{
        AsyncDieselConnectionManager,
        deadpool::{Object as DieselObject, Pool as DieselPool},
    },
    sync_connection_wrapper::SyncConnectionWrapper,
};
use diesel_dynamic_schema::dynamic_value::{DynamicRow as DieselDynamicRow, NamedField};
use uniquery::{
    compiler::{CompiledQuery, SqlCompiler, SqliteDialect},
    node::{OperationNode, query::SelectQueryNode, value::SqlValue},
};

use crate::{
    Executor,
    database::Pool,
    row::{ColumnInfo, DynamicRow},
    value::DatabaseValue,
};

// -------------------- Errors --------------------

#[derive(Debug, thiserror::Error)]
pub enum DieselSqliteError {
    #[error("Diesel pool error: {0}")]
    Pool(String),
    #[error("Diesel query error: {0}")]
    Query(#[from] diesel::result::Error),
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] uniquery::compiler::CompileError),
    #[error("unsupported SQLite parameter: {0}")]
    UnsupportedValue(String),
}

// -------------------- Connection Types --------------------

/// The underlying async SQLite connection type. It is also the borrowed
/// execution context supplied to Diesel's callback-scoped transaction API.
pub type DieselSqliteRawConnection = SyncConnectionWrapper<SqliteConnection>;

type AsyncSqliteConnection = DieselSqliteRawConnection;
type RawDynamicRow = DieselDynamicRow<NamedField<Option<DatabaseValue>>>;

#[derive(Clone)]
pub struct DieselSqlitePool {
    pool: DieselPool<AsyncSqliteConnection>,
}

/// Diesel Async's SQLite wrapper currently runs synchronous SQLite work on a
/// blocking thread. This initial pool intentionally serializes access to one
/// connection so `:memory:` remains a single shared database.
pub struct DieselSqliteConnection {
    connection: DieselObject<AsyncSqliteConnection>,
}

// -------------------- Pool & Connection Methods --------------------

impl DieselSqlitePool {
    pub async fn connect(url: &str) -> Result<Self, DieselSqliteError> {
        let manager = AsyncDieselConnectionManager::<AsyncSqliteConnection>::new(url);
        let pool = DieselPool::builder(manager)
            .max_size(1)
            .build()
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;
        Ok(Self { pool })
    }

    pub async fn in_memory() -> Result<Self, DieselSqliteError> {
        Self::connect(":memory:").await
    }

    pub async fn execute_raw(&mut self, sql: &str) -> Result<usize, DieselSqliteError> {
        let mut connection = self.acquire().await?;
        connection.execute_raw(sql).await
    }
}

impl DieselSqliteConnection {
    pub async fn execute_raw(&mut self, sql: &str) -> Result<usize, DieselSqliteError> {
        Ok(sql_query(sql).execute(&mut *self.connection).await?)
    }
}

// -------------------- Executor & Pool Implementations --------------------

impl Executor for DieselSqlitePool {
    type Error = DieselSqliteError;
}

impl Executor for DieselSqliteConnection {
    type Error = DieselSqliteError;
}

impl Executor for DieselSqliteRawConnection {
    type Error = DieselSqliteError;
}

#[async_trait]
impl Pool for DieselSqlitePool {
    type Connection = DieselSqliteConnection;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        let connection = self
            .pool
            .get()
            .await
            .map_err(|error| DieselSqliteError::Pool(error.to_string()))?;

        Ok(DieselSqliteConnection { connection })
    }
}

// -------------------- Query Compilation --------------------

pub(super) fn compile<T: Into<OperationNode>>(node: T) -> Result<CompiledQuery, DieselSqliteError> {
    let operation = node.into();
    crate::compiler::ensure_values_are_bound(&operation)
        .map_err(|message| DieselSqliteError::UnsupportedValue(message.into()))?;

    let mut dialect = SqliteDialect::default();
    Ok(dialect.compile_query(&operation)?)
}

// -------------------- Result Conversion --------------------

pub(super) fn affected_rows(rows: usize) -> Result<u64, DieselSqliteError> {
    u64::try_from(rows).map_err(|_| {
        DieselSqliteError::UnsupportedValue("rows affected does not fit in u64".into())
    })
}

// -------------------- Parameter Binding --------------------

// `BoxedSqlQuery` keeps its Rust type stable while parameters are appended in
// a runtime loop. Each branch still uses Diesel's typed bind API; values are
// never interpolated into SQL.

macro_rules! bind_sqlite_parameters {
    ($sql:expr, $parameters:expr) => {{
        let mut query = sql_query($sql).into_boxed::<Sqlite>();

        for value in $parameters {
            query = match value {
                SqlValue::Null => query.bind::<Nullable<Text>, _>(None::<String>),
                SqlValue::Bool(value) => query.bind::<Bool, _>(value),
                SqlValue::Int(value) => query.bind::<BigInt, _>(value),
                SqlValue::Float(value) => query.bind::<Double, _>(value),
                SqlValue::BigInt(value) => {
                    let value = i64::try_from(value).map_err(|_| {
                        DieselSqliteError::UnsupportedValue(
                            "i128 values outside SQLite's signed 64-bit integer range".into(),
                        )
                    })?;
                    query.bind::<BigInt, _>(value)
                }
                SqlValue::String(value) => query.bind::<Text, _>(value),
                SqlValue::Bytes(value) => query.bind::<Binary, _>(value),
                SqlValue::Array(_) => {
                    return Err(DieselSqliteError::UnsupportedValue(
                        "SQLite array parameters are not supported".into(),
                    ));
                }
            };
        }

        query
    }};
}

// -------------------- Query Execution --------------------

pub(super) async fn search_on(
    connection: &mut AsyncSqliteConnection,
    node: SelectQueryNode,
) -> Result<Vec<DynamicRow>, DieselSqliteError> {
    let compiled = compile(node)?;
    let query = bind_sqlite_parameters!(compiled.sql, compiled.parameters);
    let rows: Vec<RawDynamicRow> = query.load(connection).await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let mut columns = Vec::with_capacity(row.len());
            let mut values = Vec::with_capacity(row.len());

            for field in &row {
                columns.push(ColumnInfo {
                    name: field.name.clone(),
                    type_name: None,
                    nullable: None,
                });
                values.push(field.value.clone().unwrap_or(DatabaseValue::Null));
            }

            DynamicRow::new(columns, values)
        })
        .collect())
}

pub(super) async fn execute_on<T: Into<OperationNode>>(
    connection: &mut AsyncSqliteConnection,
    node: T,
) -> Result<usize, DieselSqliteError> {
    let compiled = compile(node)?;
    let query = bind_sqlite_parameters!(compiled.sql, compiled.parameters);

    Ok(query.execute(connection).await?)
}

// -------------------- Transaction Support --------------------

impl crate::Transactional for DieselSqlitePool {
    type Transaction<'a>
        = DieselSqliteRawConnection
    where
        Self: 'a;

    async fn transaction<T: Send, F: Send>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        F: for<'a> std::ops::AsyncFnOnce(&'a mut Self::Transaction<'a>) -> Result<T, Self::Error>,
    {
        let mut connection = self.acquire().await?;

        connection
            .connection
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}

impl crate::Transactional for DieselSqliteConnection {
    type Transaction<'a>
        = DieselSqliteRawConnection
    where
        Self: 'a;

    async fn transaction<T: Send, F: Send>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        F: for<'a> std::ops::AsyncFnOnce(&'a mut Self::Transaction<'a>) -> Result<T, Self::Error>,
    {
        self.connection
            .transaction(async move |raw| callback(raw).await)
            .await
    }
}
