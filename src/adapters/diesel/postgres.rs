//! PostgreSQL adapter built on Diesel Async.

use async_trait::async_trait;
use diesel::{
    deserialize::{self, FromSql},
    pg::{Pg, PgTypeMetadata, PgValue},
    serialize::{self, IsNull, Output, ToSql},
    sql_types::{BigInt, Binary, Bool, Double, HasSqlType, SqlType, Text, is_nullable},
};
use diesel_async::pooled_connection::{
    AsyncDieselConnectionManager,
    deadpool::{Object as DieselObject, Pool as DieselPool},
};
use uniquery::{
    compiler::PostgresDialect,
    node::{OperationNode, query::SelectQueryNode},
};

use super::common::{
    DieselBackend, DieselError, DieselValueDecode, execute_generic, execute_raw_generic,
    search_generic,
};
use crate::{DatabaseValue, DynamicRow, adapters::common::ExecOutcome};

/// Errors returned by the Diesel PostgreSQL adapter.
///
/// This is an alias for the shared [`DieselError`] type.
pub type DieselPostgresError = DieselError;

// -------------------- Backend Type Aliases & Constructors --------------------

/// Native asynchronous Diesel connection for this backend.
pub type DieselPostgresRawConnection = diesel_async::AsyncPgConnection;
/// The pool of [`DieselPostgresRawConnection`]s (a `deadpool` pool).
pub type DieselPostgresPool = DieselPool<DieselPostgresRawConnection>;
/// A connection checked out of a [`DieselPostgresPool`]; returned to the pool
/// when dropped.
pub type DieselPostgresConnection = DieselObject<DieselPostgresRawConnection>;

// -------------------- Backend capability registration --------------------

crate::adapters::common::impl_adapter_capabilities!(
    [impl] DieselPostgresConnection,
    DieselError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl] DieselPostgresPool,
    DieselError
);

/// Builds a Diesel Async PostgreSQL pool for `url`, holding at most
/// `max_connections` connections.
///
/// Connections are opened lazily, so a bad `url` surfaces when the first
/// connection is acquired rather than here.
///
/// # Examples
///
/// ```no_run
/// use unidatabase::Poolable;
/// use unidatabase::adapters::diesel::{DieselPostgresError, connect_postgres_pool};
///
/// # async fn demo() -> Result<(), DieselPostgresError> {
/// let pool = connect_postgres_pool("postgres://user:password@localhost/app", 5).await?;
/// let _connection = pool.acquire().await?;
/// # Ok(())
/// # }
/// ```
pub async fn connect_postgres_pool(
    url: &str,
    max_connections: usize,
) -> Result<DieselPostgresPool, DieselPostgresError> {
    let manager = AsyncDieselConnectionManager::<DieselPostgresRawConnection>::new(url);
    DieselPool::builder(manager)
        .max_size(max_connections)
        .build()
        .map_err(|error| DieselPostgresError::Pool(error.to_string()))
}

// -------------------- Backend Configuration & Capabilities --------------------

/// SQL type marker for PostgreSQL's `unknown` pseudo-type (OID 705).
struct PgUnknown;

impl SqlType for PgUnknown {
    type IsNull = is_nullable::NotNull;
}

impl HasSqlType<PgUnknown> for Pg {
    fn metadata(_lookup: &mut Self::MetadataLookup) -> PgTypeMetadata {
        PgTypeMetadata::new(705, 0)
    }
}

/// Value bound for PostgreSQL `NULL` parameters with the `unknown` type.
#[derive(Debug, Clone, Copy)]
struct PgNull;

impl ToSql<PgUnknown, Pg> for PgNull {
    fn to_sql<'b>(&'b self, _out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        Ok(IsNull::Yes)
    }
}

#[async_trait]
impl DieselBackend for DieselPostgresRawConnection {
    type Dialect = PostgresDialect;
    const LAST_INSERT_ID_SQL: Option<&'static str> = None;

    async fn search_query(
        &mut self,
        node: SelectQueryNode,
    ) -> Result<Vec<DynamicRow>, DieselError> {
        search_generic::<Self, PostgresDialect, PgUnknown, PgNull>(self, node, || PgNull).await
    }

    async fn execute_query(
        &mut self,
        node: OperationNode,
        want_insert_id: bool,
    ) -> Result<ExecOutcome, DieselError> {
        execute_generic::<Self, PostgresDialect, PgUnknown, PgNull>(
            self,
            node,
            want_insert_id,
            Self::LAST_INSERT_ID_SQL,
            || PgNull,
        )
        .await
    }

    async fn raw_query(&mut self, sql: &str) -> Result<u64, DieselError> {
        execute_raw_generic::<Self>(self, sql).await
    }
}

macro_rules! impl_postgres_extras {
    ($ty:ty) => {
        $crate::adapters::common::impl_server_schema_capabilities!(
            [impl] $ty, DieselPostgresError
        );
        $crate::adapters::common::impl_mergeable_capability!(
            [impl] $ty, DieselPostgresError
        );
        $crate::adapters::common::impl_schema_capability!(
            [impl] $ty, DieselPostgresError,
            TypeCreatable, create_type, CreateTypeNode
        );
        $crate::adapters::common::impl_schema_capability!(
            [impl] $ty, DieselPostgresError,
            TypeDroppable, drop_type, DropTypeNode
        );
        $crate::adapters::common::impl_schema_capability!(
            [impl] $ty, DieselPostgresError,
            TypeAlterable, alter_type, AlterTypeNode
        );
        $crate::adapters::common::impl_schema_capability!(
            [impl] $ty, DieselPostgresError,
            MaterializedViewRefreshable,
            refresh_materialized_view,
            RefreshMaterializedViewNode
        );
    };
}

impl_postgres_extras!(DieselPostgresRawConnection);
impl_postgres_extras!(DieselPostgresConnection);
impl_postgres_extras!(DieselPostgresPool);

// -------------------- Dynamic Value Deserialization --------------------

impl DieselValueDecode for Pg {
    fn decode_value(value: PgValue<'_>) -> deserialize::Result<DatabaseValue> {
        match value.get_oid().get() {
            16 => <bool as FromSql<Bool, Pg>>::from_sql(value).map(DatabaseValue::Bool),
            21 => <i16 as FromSql<diesel::sql_types::SmallInt, Pg>>::from_sql(value)
                .map(|v| DatabaseValue::Int(v as i64)),
            23 => <i32 as FromSql<diesel::sql_types::Integer, Pg>>::from_sql(value)
                .map(|v| DatabaseValue::Int(v as i64)),
            20 => <i64 as FromSql<BigInt, Pg>>::from_sql(value).map(DatabaseValue::Int),
            700 => <f32 as FromSql<diesel::sql_types::Float, Pg>>::from_sql(value)
                .map(|v| DatabaseValue::Float(v as f64)),
            701 => <f64 as FromSql<Double, Pg>>::from_sql(value).map(DatabaseValue::Float),
            17 => <Vec<u8> as FromSql<Binary, Pg>>::from_sql(value).map(DatabaseValue::Bytes),
            19 | 25 | 1042 | 1043 => {
                <String as FromSql<Text, Pg>>::from_sql(value).map(DatabaseValue::String)
            }
            oid => Err(format!("Unsupported PostgreSQL type OID {oid}").into()),
        }
    }
}
