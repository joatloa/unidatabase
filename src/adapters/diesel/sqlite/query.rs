use async_trait::async_trait;
use diesel::{
    deserialize::{self, FromSql},
    sqlite::{SqliteType, SqliteValue},
};
use diesel_dynamic_schema::dynamic_value::Any;
use uniquery::node::query::{DeleteQueryNode, InsertQueryNode, SelectQueryNode, UpdateQueryNode};

use super::*;
use crate::{
    DeleteResult, InsertResult, UpdateResult,
    capabilities::{Deletable, Insertable, Searchable, Updatable},
};

// -------------------- Connection Capabilities --------------------

#[async_trait]
impl Searchable for DieselSqliteConnection {
    type Row = DynamicRow;

    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error> {
        search_on(&mut *self.connection, node).await
    }
}

#[async_trait]
impl Insertable for DieselSqliteConnection {
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(&mut *self.connection, node).await?;

        Ok(InsertResult {
            rows_affected: affected_rows(rows_affected)?,
            last_insert_id: None,
        })
    }
}

#[async_trait]
impl Updatable for DieselSqliteConnection {
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(&mut *self.connection, node).await?;

        Ok(UpdateResult {
            rows_affected: affected_rows(rows_affected)?,
        })
    }
}

#[async_trait]
impl Deletable for DieselSqliteConnection {
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(&mut *self.connection, node).await?;

        Ok(DeleteResult {
            rows_affected: affected_rows(rows_affected)?,
        })
    }
}

// -------------------- Pool Capabilities --------------------

#[async_trait]
impl Searchable for DieselSqlitePool {
    type Row = DynamicRow;

    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error> {
        let mut connection = self.acquire().await?;
        connection.search(node).await
    }
}

#[async_trait]
impl Insertable for DieselSqlitePool {
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let mut connection = self.acquire().await?;
        connection.insert(node).await
    }
}

#[async_trait]
impl Updatable for DieselSqlitePool {
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let mut connection = self.acquire().await?;
        connection.update(node).await
    }
}

#[async_trait]
impl Deletable for DieselSqlitePool {
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let mut connection = self.acquire().await?;
        connection.delete(node).await
    }
}

// -------------------- Raw Connection Capabilities --------------------

// The borrowed raw connection is the execution context supplied inside
// Diesel's callback-scoped transaction API.

#[async_trait]
impl Searchable for DieselSqliteRawConnection {
    type Row = DynamicRow;

    async fn search(&mut self, node: SelectQueryNode) -> Result<Vec<Self::Row>, Self::Error> {
        search_on(self, node).await
    }
}

#[async_trait]
impl Insertable for DieselSqliteRawConnection {
    async fn insert(&mut self, node: InsertQueryNode) -> Result<InsertResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(self, node).await?;

        Ok(InsertResult {
            rows_affected: affected_rows(rows_affected)?,
            last_insert_id: None,
        })
    }
}

#[async_trait]
impl Updatable for DieselSqliteRawConnection {
    async fn update(&mut self, node: UpdateQueryNode) -> Result<UpdateResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(self, node).await?;

        Ok(UpdateResult {
            rows_affected: affected_rows(rows_affected)?,
        })
    }
}

#[async_trait]
impl Deletable for DieselSqliteRawConnection {
    async fn delete(&mut self, node: DeleteQueryNode) -> Result<DeleteResult, Self::Error> {
        if node.returning.is_some() {
            return Err(DieselSqliteError::UnsupportedValue(
                "DML RETURNING is not yet exposed as dynamic result rows".into(),
            ));
        }

        let rows_affected = execute_on(self, node).await?;

        Ok(DeleteResult {
            rows_affected: affected_rows(rows_affected)?,
        })
    }
}

// -------------------- Dynamic Value Deserialization --------------------

// Diesel's Any marker allows one runtime-selected FromSql implementation to
// decode SQLite's dynamically typed result columns.

impl FromSql<Any, Sqlite> for DatabaseValue {
    fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        match value.value_type() {
            Some(SqliteType::Text) => {
                <String as FromSql<Text, Sqlite>>::from_sql(value).map(DatabaseValue::String)
            }
            Some(SqliteType::Binary) => {
                <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value).map(DatabaseValue::Bytes)
            }
            Some(SqliteType::Float) => {
                <f32 as FromSql<diesel::sql_types::Float, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Float(value as f64))
            }
            Some(SqliteType::Double) => {
                <f64 as FromSql<Double, Sqlite>>::from_sql(value).map(DatabaseValue::Float)
            }
            Some(SqliteType::SmallInt) => {
                <i16 as FromSql<diesel::sql_types::SmallInt, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Integer) => {
                <i32 as FromSql<diesel::sql_types::Integer, Sqlite>>::from_sql(value)
                    .map(|value| DatabaseValue::Int(value as i64))
            }
            Some(SqliteType::Long) => {
                <i64 as FromSql<BigInt, Sqlite>>::from_sql(value).map(DatabaseValue::Int)
            }
            None => Err("SQLite returned a NULL value through the non-null decoder".into()),
        }
    }
}
