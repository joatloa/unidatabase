//! Capability registration for SQLx execution contexts.

use super::common::{SqlxBackend, SqlxError};

// -------------------- Shared capabilities --------------------

crate::adapters::common::impl_adapter_capabilities!(
    [impl<DB: SqlxBackend>] ::sqlx::Pool<DB>,
    SqlxError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl<DB: SqlxBackend>] ::sqlx::pool::PoolConnection<DB>,
    SqlxError
);
crate::adapters::common::impl_adapter_capabilities!(
    [impl<'a, DB: SqlxBackend>] ::sqlx::Transaction<'a, DB>,
    SqlxError
);

// -------------------- MySQL schema capabilities --------------------

#[cfg(feature = "sqlx-mysql")]
macro_rules! impl_mysql_capabilities {
    ([$($impl:tt)*] $ty:ty) => {
        crate::adapters::common::impl_server_schema_capabilities!(
            [$($impl)*] $ty, SqlxError
        );
    };
}

#[cfg(feature = "sqlx-mysql")]
impl_mysql_capabilities!([impl] ::sqlx::Pool<::sqlx::MySql>);
#[cfg(feature = "sqlx-mysql")]
impl_mysql_capabilities!([impl] ::sqlx::pool::PoolConnection<::sqlx::MySql>);
#[cfg(feature = "sqlx-mysql")]
impl_mysql_capabilities!([impl<'a>] ::sqlx::Transaction<'a, ::sqlx::MySql>);

// -------------------- PostgreSQL capabilities --------------------

#[cfg(feature = "sqlx-postgres")]
macro_rules! impl_postgres_capabilities {
    ([$($impl:tt)*] $ty:ty) => {
        crate::adapters::common::impl_server_schema_capabilities!(
            [$($impl)*] $ty, SqlxError
        );
        crate::adapters::common::impl_mergeable_capability!(
            [$($impl)*] $ty, SqlxError
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeCreatable, create_type, CreateTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeDroppable, drop_type, DropTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            TypeAlterable, alter_type, AlterTypeNode
        );
        crate::adapters::common::impl_schema_capability!(
            [$($impl)*] $ty, SqlxError,
            MaterializedViewRefreshable,
            refresh_materialized_view,
            RefreshMaterializedViewNode
        );
    };
}

#[cfg(feature = "sqlx-postgres")]
impl_postgres_capabilities!([impl] ::sqlx::Pool<::sqlx::Postgres>);
#[cfg(feature = "sqlx-postgres")]
impl_postgres_capabilities!([impl] ::sqlx::pool::PoolConnection<::sqlx::Postgres>);
#[cfg(feature = "sqlx-postgres")]
impl_postgres_capabilities!([impl<'a>] ::sqlx::Transaction<'a, ::sqlx::Postgres>);
