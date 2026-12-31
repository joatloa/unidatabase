//! The contract between this interface and a backend.

use std::future::Future;

use async_stream::try_stream;
use futures_core::Stream;

use crate::interface::{Adapter, CompileError, DatabaseError, DecodeError, DynamicRow, Target};

// -------------------- Types --------------------

/// What [`Target::Compiled`] is for the target of the executor `C`.
pub type Compiled<C> = <<C as Context>::Target as Target>::Compiled;

// -------------------- Traits --------------------

/// Anything that executes operations: a connection, a pool or a transaction.
///
/// Every capability builds on this trait, so one executor has one target and
/// one error type however many capabilities it has.
pub trait Context: Send {
    /// The kind of database behind this executor.
    type Target: Target;

    /// The error returned by every capability of this executor.
    type Error: DatabaseError + From<CompileError> + From<DecodeError>;

    /// The driver library behind this executor.
    const ADAPTER: Adapter;
}

/// The primitives a backend provides.
///
/// Implementing this trait gives an executor every capability its target
/// supports. The primitives differ only in what they report, so a backend
/// needs no knowledge of the individual capabilities. Only `fetch` and `run`
/// are required.
///
/// # Examples
///
/// A backend that only records what it is asked to run:
///
/// ```
/// use unidatabase::{
///     Adapter, Context, Driver, DynamicRow, Error, Sqlite, Statement,
/// };
///
/// #[derive(Default)]
/// struct Recorder(Vec<String>);
///
/// impl Context for Recorder {
///     type Target = Sqlite;
///     type Error = Error;
///     const ADAPTER: Adapter = Adapter::Other;
/// }
///
/// impl Driver for Recorder {
///     async fn fetch(&mut self, statement: Statement) -> Result<Vec<DynamicRow>, Error> {
///         self.0.push(statement.sql);
///         Ok(Vec::new())
///     }
///
///     async fn run(&mut self, statement: Statement) -> Result<u64, Error> {
///         self.0.push(statement.sql);
///         Ok(0)
///     }
/// }
/// ```
pub trait Driver: Context {
    /// Runs a statement and returns every row it produces.
    fn fetch(
        &mut self,
        statement: Compiled<Self>,
    ) -> impl Future<Output = Result<Vec<DynamicRow>, Self::Error>> + Send;

    /// Runs a statement and returns its rows one by one.
    ///
    /// The default loads all of them first. A backend that can read them as
    /// they arrive should do so. The executor stays busy until the stream ends or
    /// is dropped.
    fn fetch_stream(
        &mut self,
        statement: Compiled<Self>,
    ) -> impl Stream<Item = Result<DynamicRow, Self::Error>> + Send {
        try_stream! {
            for row in self.fetch(statement).await? {
                yield row;
            }
        }
    }

    /// Runs a statement and returns the number of affected rows.
    fn run(
        &mut self,
        statement: Compiled<Self>,
    ) -> impl Future<Output = Result<u64, Self::Error>> + Send;
}
