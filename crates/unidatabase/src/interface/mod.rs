//! The backend-independent interface: what an executor can do, what can be
//! executed on it, and the data that crosses the boundary between them.
//!
//! # Two sides
//!
//! **Executors** (connections, pools, transactions) implement the `Execute*`
//! capabilities, such as [`ExecuteSearch`] or [`ExecuteInsert`]. A capability
//! takes a compiled statement, runs it and shapes the result.
//!
//! **Inputs** (query builders, syntax trees) implement the matching `-able`
//! traits, such as [`Searchable`] or [`Insertable`]. An input compiles itself
//! for the executor's [`Target`] and delegates to the capability. These traits
//! exist for ergonomics; they add no ability an executor does not already have.
//!
//! That gives three ways to run a query:
//!
//! ```text
//! builder.execute(&mut db).await?;                 // through the input
//! db.execute_search(builder.compile_for(&db)?).await?;   // compile, then pass on
//! db.execute_search("SELECT * FROM users").await?; // SQL written by hand
//! ```
//!
//! # What is not checked
//!
//! An executor runs whatever it is given. Nothing verifies that a string passed
//! to [`execute_search`](ExecuteSearch::execute_search) is a `SELECT`, so a
//! capability bound states intent and is not a security boundary. Keeping the
//! statement and the method consistent is the caller's responsibility.
//!
//! # Implementing a backend
//!
//! An SQL backend implements [`Context`] and the two methods of [`Driver`],
//! and receives every capability its database supports. A backend that is not
//! SQL-shaped defines its own [`Target`] and can implement individual
//! capabilities directly instead.
//!
//! # Example
//!
//! Application code names only the capabilities it needs:
//!
//! ```
//! use unidatabase::{ExecuteInsert, ExecuteSearch, SqlTarget, params};
//!
//! async fn add_user<C>(db: &mut C, name: &str) -> Result<Vec<(i64, String)>, C::Error>
//! where
//!     C: ExecuteInsert + ExecuteSearch,
//!     C::Target: SqlTarget,
//! {
//!     db.execute_insert(("INSERT INTO users (name) VALUES (?)", params![name]))
//!         .await?;
//!     db.execute_search("SELECT id, name FROM users").await
//! }
//! ```
//!

pub mod backend;
pub mod capabilities;
pub mod contexts;
pub mod driver;
pub mod error;
pub mod migration;
pub mod results;
pub mod row;
mod shared;
pub mod statement;
pub mod value;

pub use backend::*;
pub use capabilities::*;
pub use contexts::*;
pub use driver::*;
pub use error::*;
pub use migration::*;
pub use results::*;
pub use row::*;
pub use statement::*;
pub use value::*;
