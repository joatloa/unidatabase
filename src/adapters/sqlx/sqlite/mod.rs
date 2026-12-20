pub mod query;
pub mod schema;

use async_trait::async_trait;
use sqlx::{
    Column, Row, Transaction, TypeInfo, ValueRef,
    pool::PoolConnection,
    sqlite::{Sqlite, SqliteConnection, SqlitePool, SqlitePoolOptions, SqliteRow},
};
use uniquery::node::query::SelectQueryNode;
use uniquery::{
    compiler::{CompiledQuery, SqlCompiler, SqliteDialect},
    node::{OperationNode, value::SqlValue},
};

use crate::{
    DeleteResult, Executor, InsertResult, UpdateResult,
    database::Pool,
    row::{ColumnInfo, DynamicRow},
    value::DatabaseValue,
};

// -------------------- Errors --------------------

#[derive(Debug, thiserror::Error)]
pub enum SqlxSqliteError {
    #[error("SQLx error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("Uniquery compilation error: {0}")]
    Compile(#[from] uniquery::compiler::CompileError),
    #[error("unsupported SQLite parameter: {0}")]
    UnsupportedValue(String),
}

// -------------------- Pool, Connection & Transaction Types --------------------

#[derive(Clone)]
pub struct SqlxSqlitePool {
    pool: SqlitePool,
}

pub struct SqlxSqliteConnection {
    connection: PoolConnection<Sqlite>,
}

pub struct SqlxSqliteTransaction<'a> {
    transaction: &'a mut Transaction<'static, Sqlite>,
}

// -------------------- Connection Access --------------------

trait SqliteConnectionAccess {
    fn raw_connection(&mut self) -> &mut SqliteConnection;
}

impl SqliteConnectionAccess for SqlxSqliteConnection {
    fn raw_connection(&mut self) -> &mut SqliteConnection {
        &mut *self.connection
    }
}

impl SqliteConnectionAccess for SqlxSqliteTransaction<'_> {
    fn raw_connection(&mut self) -> &mut SqliteConnection {
        &mut **self.transaction
    }
}

// -------------------- Pool & Connection Methods --------------------

impl SqlxSqlitePool {
    pub async fn connect(url: &str) -> Result<Self, SqlxSqliteError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect(url)
            .await?;
        Ok(Self { pool })
    }

    /// Creates a single-connection in-memory database. Keeping the pool at one
    /// connection ensures every operation observes the same SQLite database.
    pub async fn in_memory() -> Result<Self, SqlxSqliteError> {
        Self::connect("sqlite::memory:").await
    }

    pub async fn execute_raw(&mut self, sql: &str) -> Result<u64, SqlxSqliteError> {
        let mut connection = self.pool.acquire().await?;
        Ok(sqlx::query(sql)
            .execute(&mut *connection)
            .await?
            .rows_affected())
    }
}

impl SqlxSqliteConnection {
    pub async fn execute_raw(&mut self, sql: &str) -> Result<u64, SqlxSqliteError> {
        Ok(sqlx::query(sql)
            .execute(&mut *self.connection)
            .await?
            .rows_affected())
    }
}

// -------------------- Executor & Pool Implementations --------------------

impl Executor for SqlxSqlitePool {
    type Error = SqlxSqliteError;
}

impl Executor for SqlxSqliteConnection {
    type Error = SqlxSqliteError;
}

impl Executor for SqlxSqliteTransaction<'_> {
    type Error = SqlxSqliteError;
}

#[async_trait]
impl Pool for SqlxSqlitePool {
    type Connection = SqlxSqliteConnection;

    async fn acquire(&self) -> Result<Self::Connection, Self::Error> {
        Ok(SqlxSqliteConnection {
            connection: self.pool.acquire().await?,
        })
    }
}

// -------------------- Query Compilation --------------------

pub(super) fn compile<T: Into<OperationNode>>(node: T) -> Result<CompiledQuery, SqlxSqliteError> {
    let operation = node.into();
    crate::compiler::ensure_values_are_bound(&operation)
        .map_err(|message| SqlxSqliteError::UnsupportedValue(message.into()))?;
    let mut dialect = SqliteDialect::default();
    Ok(dialect.compile_query(&operation)?)
}

// -------------------- Dynamic Row Mapping --------------------

pub(super) fn map_row(row: SqliteRow) -> Result<DynamicRow, SqlxSqliteError> {
    let mut columns = Vec::with_capacity(row.len());
    let mut values = Vec::with_capacity(row.len());

    for (index, column) in row.columns().iter().enumerate() {
        columns.push(ColumnInfo {
            name: column.name().to_owned(),
            type_name: Some(column.type_info().name().to_owned()),
            nullable: None,
        });

        let raw = row.try_get_raw(index)?;
        if raw.is_null() {
            values.push(DatabaseValue::Null);
            continue;
        }

        let type_name = raw.type_info().name().to_ascii_uppercase();
        let value = match type_name.as_str() {
            "INTEGER" | "INT" | "BIGINT" => DatabaseValue::Int(row.try_get(index)?),
            "REAL" | "FLOAT" | "DOUBLE" => DatabaseValue::Float(row.try_get(index)?),
            "BLOB" => DatabaseValue::Bytes(row.try_get(index)?),
            "TEXT" | "VARCHAR" | "CHAR" | "CLOB" => DatabaseValue::String(row.try_get(index)?),
            other => {
                return Err(SqlxSqliteError::UnsupportedValue(format!(
                    "SQLite returned an unsupported storage type `{other}` for column `{}`",
                    column.name()
                )));
            }
        };
        values.push(value);
    }

    Ok(DynamicRow::new(columns, values))
}

// -------------------- Parameter Binding --------------------

macro_rules! bind_sqlite_parameters {
    ($sql:expr, $parameters:expr) => {{
        let mut query = sqlx::query::<Sqlite>($sql);
        for value in $parameters {
            query = match value {
                SqlValue::Null => query.bind(Option::<String>::None),
                SqlValue::Bool(value) => query.bind(value),
                SqlValue::Int(value) => query.bind(value),
                SqlValue::Float(value) => query.bind(value),
                SqlValue::BigInt(value) => {
                    let value = i64::try_from(value).map_err(|_| {
                        SqlxSqliteError::UnsupportedValue(
                            "i128 values outside SQLite's signed 64-bit integer range".into(),
                        )
                    })?;
                    query.bind(value)
                }
                SqlValue::String(value) => query.bind(value),
                SqlValue::Bytes(value) => query.bind(value),
                SqlValue::Array(_) => {
                    return Err(SqlxSqliteError::UnsupportedValue(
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
    connection: &mut SqliteConnection,
    node: SelectQueryNode,
) -> Result<Vec<DynamicRow>, SqlxSqliteError> {
    let compiled = compile(node)?;
    let query = bind_sqlite_parameters!(&compiled.sql, compiled.parameters);
    let rows = query.fetch_all(connection).await?;
    rows.into_iter().map(map_row).collect()
}

pub(super) async fn execute_on<T: Into<OperationNode>>(
    connection: &mut SqliteConnection,
    node: T,
) -> Result<sqlx::sqlite::SqliteQueryResult, SqlxSqliteError> {
    let compiled = compile(node)?;
    let query = bind_sqlite_parameters!(&compiled.sql, compiled.parameters);
    Ok(query.execute(connection).await?)
}

// -------------------- Transaction Support --------------------

impl crate::Transactional for SqlxSqlitePool {
    type Transaction<'a>
        = SqlxSqliteTransaction<'a>
    where
        Self: 'a;

    async fn transaction<T: Send, F: Send>(&mut self, callback: F) -> Result<T, Self::Error>
    where
        F: for<'a> std::ops::AsyncFnOnce(&'a mut Self::Transaction<'a>) -> Result<T, Self::Error>,
    {
        let mut transaction = self.pool.begin().await?;

        let result = {
            let mut executor = SqlxSqliteTransaction {
                transaction: &mut transaction,
            };
            callback(&mut executor).await
        };

        match result {
            Ok(value) => {
                transaction.commit().await?;
                Ok(value)
            }
            Err(error) => {
                transaction.rollback().await?;
                Err(error)
            }
        }
    }
}
