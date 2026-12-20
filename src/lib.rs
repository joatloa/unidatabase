//! Backend-neutral database capabilities for Uniquery.
//!
//! Uniquery owns query construction and SQL compilation. Unidatabase owns
//! operation capabilities, pool acquisition, transaction lifecycle, dynamic
//! rows and values, and backend adapters.

pub mod adapters;
pub mod capabilities;
pub mod contexts;
pub mod data;
pub mod error;

pub use contexts::{Poolable, Transactionable};
pub use data::{
    ColumnInfo, DatabaseRow, DatabaseValue, DeleteResult, DynamicRow, InsertResult, MergeResult,
    UpdateResult,
};
pub use error::{Error, ErrorKind};
