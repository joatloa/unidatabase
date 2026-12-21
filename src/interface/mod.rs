//! Backend-independent traits for database execution.
//!
//! This module defines the interfaces that application code and backend
//! adapters use to interact with databases without depending on a specific
//! driver.
//!
//! # Architecture
//!
//! * [`capabilities`] defines independent operation traits such as
//!   [`Searchable`](capabilities::Searchable),
//!   [`Insertable`](capabilities::Insertable) and
//!   [`RawExecutable`](capabilities::RawExecutable). Types implement only the
//!   capabilities they support.
//! * [`contexts`] defines traits for obtaining and managing execution
//!   contexts, including [`Poolable`](contexts::Poolable) and
//!   [`Transactionable`](contexts::Transactionable).
//! * [`backend`] defines [`Backend`](backend::Backend), which exposes the
//!   adapter and SQL dialect associated with an execution context.
//!
//! These traits are implemented by the bundled adapters and can also be
//! implemented by custom backends.
//!
//! # Backend-agnostic code
//!
//! Functions can express their requirements through trait bounds, without
//! depending on a particular database driver:
//!
//! ```
//! use unidatabase::interface::capabilities::RawExecutable;
//!
//! async fn enable_foreign_keys<C: RawExecutable>(
//!     db: &mut C,
//! ) -> Result<(), C::Error> {
//!     db.execute_raw("PRAGMA foreign_keys = ON").await?;
//!     Ok(())
//! }
//! ```

pub mod backend;
pub mod capabilities;
pub mod contexts;

pub use backend::{Adapter, Backend, Dialect};
pub use capabilities::{Migration, Migrator};
pub use contexts::{Poolable, Transactionable};
