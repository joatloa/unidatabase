//! Executor capabilities (`Execute*`) and their inputs (`-able`).
//!
//! Each operation is a pair of traits:
//!
//! | Executor | Input | Result |
//! |---|---|---|
//! | [`ExecuteSearch`] | [`Searchable`] | rows |
//! | [`ExecuteInsert`] | [`Insertable`] | [`InsertResult`](crate::interface::InsertResult), or rows |
//! | [`ExecuteUpdate`] | [`Updatable`] | [`UpdateResult`](crate::interface::UpdateResult), or rows |
//! | [`ExecuteDelete`] | [`Deletable`] | [`DeleteResult`](crate::interface::DeleteResult), or rows |
//! | [`ExecuteMerge`] | [`Mergeable`] | [`MergeResult`](crate::interface::MergeResult), or rows |
//! | [`ExecuteSql`] | [`Sqlable`] | affected row count, or rows |
//! | `ExecuteCreateTable` and the other schema traits | `TableCreatable` and so on | `()` |
//!
//! # `RETURNING`
//!
//! A statement cannot be inspected for a `RETURNING` clause, so the method
//! chooses the result: use the `_returning` form to receive rows. The plain
//! form of a statement that has the clause discards its rows.
//!
//! # Method names on inputs
//!
//! Inputs compile through `into_compiled`, which does not collide with the
//! `compile` methods that query builders already have.
//!
//! Every input trait calls its method `execute`. A type implementing several of
//! them has to be disambiguated: `Sqlable::execute(value, &mut db)`.

mod query;
mod schema;
mod sql;

pub use query::*;
pub use schema::*;
pub use sql::*;
