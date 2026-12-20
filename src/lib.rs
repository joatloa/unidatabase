//! Backend-neutral database capabilities for Uniquery.
//!
//! Uniquery owns query construction and SQL compilation. Unidatabase owns
//! execution, connection management, transactions, rows, and values.

pub mod capabilities;
mod compiler;
pub mod database;
pub mod error;
pub mod executor;
pub mod result;
pub mod row;
pub mod transaction;
pub mod value;

pub mod adapters;

pub use error::{Error, ErrorKind};
pub use executor::Executor;
pub use result::{DeleteResult, InsertResult, MergeResult, UpdateResult};
pub use row::{ColumnInfo, DatabaseRow, DynamicRow};
pub use transaction::Transactional;
pub use value::DatabaseValue;
