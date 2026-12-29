//! Obtaining connections and running transactions.

use std::future::Future;

use crate::interface::Context;

// -------------------- Pools --------------------

/// An executor that hands out dedicated connections.
///
/// A pool is a shared handle, so a reference to one is an executor too: use
/// `&mut &pool` where an executor is expected. Each operation runs on a
/// connection of its own.
///
/// ```
/// use unidatabase::{Driver, ExecuteSearch, Poolable, SqlTarget};
///
/// async fn count<P>(pool: &P) -> Result<Vec<(i64,)>, P::Error>
/// where
///     P: Poolable<Target: SqlTarget, Connection: Driver>,
/// {
///     (&mut &*pool).execute_search("SELECT COUNT(*) FROM users").await
/// }
/// ```
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, Poolable, SqlTarget};
///
/// async fn setup<P>(pool: &P) -> Result<u64, P::Error>
/// where
///     P: Poolable,
///     P::Target: SqlTarget,
///     P::Connection: ExecuteSql,
/// {
///     let mut connection = pool.acquire().await?;
///     connection.execute_sql("PRAGMA foreign_keys = ON").await
/// }
/// ```
pub trait Poolable: Context + Sync {
    /// The connection type handed out.
    type Connection: Context<Target = Self::Target, Error = Self::Error>;

    /// Waits for a connection. Dropping it returns it to the pool.
    fn acquire(&self) -> impl Future<Output = Result<Self::Connection, Self::Error>> + Send;
}

// -------------------- Transaction Options --------------------

/// How a transaction is started.
///
/// # Examples
///
/// ```
/// use unidatabase::TransactionOptions;
///
/// let options = TransactionOptions::new().read_only();
/// assert!(options.is_read_only());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct TransactionOptions {
    read_only: bool,
}

impl TransactionOptions {
    /// A transaction that can read and write.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares that the transaction does not write.
    ///
    /// PostgreSQL and MySQL reject writes in such a transaction. SQLite does
    /// not, but the transaction no longer takes the write lock, so it neither
    /// waits for writers nor makes them wait. Has no effect on a savepoint.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Whether [`read_only`](Self::read_only) was called.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }
}

// -------------------- Transaction Callbacks --------------------

/// A transaction callback whose future is `Send`.
///
/// Implemented automatically for async closures that take `&mut Transaction` and
/// return `Result<T, E>`. It only exists because Rust cannot yet put a `Send`
/// bound on the future of an `AsyncFnOnce`.
pub trait TransactionCallback<Transaction, T, E>: Send {
    /// Calls the callback.
    fn call(self, transaction: &mut Transaction) -> impl Future<Output = Result<T, E>> + Send;
}

impl<F, Transaction, T, E> TransactionCallback<Transaction, T, E> for F
where
    F: for<'a> SendFnOnce<&'a mut Transaction, Result<T, E>> + Send,
{
    fn call(self, transaction: &mut Transaction) -> impl Future<Output = Result<T, E>> + Send {
        self.call_once(transaction)
    }
}

/// `FnOnce(Input) -> impl Future<Output = Output> + Send`.
#[doc(hidden)]
pub trait SendFnOnce<Input, Output> {
    type Future: Future<Output = Output> + Send;

    fn call_once(self, input: Input) -> Self::Future;
}

impl<F, Input, Output, Fut> SendFnOnce<Input, Output> for F
where
    F: FnOnce(Input) -> Fut,
    Fut: Future<Output = Output> + Send,
{
    type Future = Fut;

    fn call_once(self, input: Input) -> Fut {
        self(input)
    }
}

// -------------------- Transactions --------------------

/// An executor that can run work atomically.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, SqlTarget, Transactionable};
///
/// async fn seed<D>(db: &mut D) -> Result<u64, D::Error>
/// where
///     D: Transactionable,
///     D::Target: SqlTarget,
///     D::Transaction: ExecuteSql,
/// {
///     db.transaction(async |tx| {
///         tx.execute_sql("INSERT INTO accounts (balance) VALUES (100)").await?;
///         tx.execute_sql("INSERT INTO accounts (balance) VALUES (200)").await
///     })
///     .await
/// }
/// ```
///
/// The callback can fail with any error that converts from the executor's, and
/// every error rolls the transaction back:
///
/// ```
/// use unidatabase::{ExecuteUpdate, SqlTarget, Transactionable};
///
/// enum TransferError<E> {
///     InsufficientFunds,
///     Database(E),
/// }
///
/// impl<E> From<E> for TransferError<E> {
///     fn from(error: E) -> Self {
///         Self::Database(error)
///     }
/// }
///
/// async fn withdraw<D>(db: &mut D) -> Result<(), TransferError<D::Error>>
/// where
///     D: Transactionable,
///     D::Target: SqlTarget,
///     D::Transaction: ExecuteUpdate,
/// {
///     db.transaction(async |tx| {
///         let sql = "UPDATE accounts SET balance = balance - 10 WHERE balance >= 10";
///         if tx.execute_update(sql).await?.rows_affected == 0 {
///             return Err(TransferError::InsufficientFunds);
///         }
///         Ok(())
///     })
///     .await
/// }
/// ```
pub trait Transactionable: Context {
    /// The executor passed to the callback.
    type Transaction: Context<Target = Self::Target, Error = Self::Error>;

    /// Runs `callback` in a transaction, committing if it returns `Ok` and
    /// rolling back if it returns `Err`.
    ///
    /// On SQLite the transaction takes the write lock at once, waiting for it
    /// as long as the connection's busy timeout allows. A transaction that only
    /// reads can avoid that with [`transaction_with`](Self::transaction_with).
    ///
    /// # Errors
    ///
    /// Returns the callback's error, or the error from beginning or committing
    /// the transaction. If rolling back fails, that error is returned instead
    /// of the callback's.
    fn transaction<T, E, F>(&mut self, callback: F) -> impl Future<Output = Result<T, E>> + Send
    where
        T: Send,
        E: From<Self::Error> + Send,
        F: for<'a> AsyncFnOnce(&'a mut Self::Transaction) -> Result<T, E>
            + TransactionCallback<Self::Transaction, T, E>,
    {
        self.transaction_with(TransactionOptions::new(), callback)
    }

    /// Like [`transaction`](Self::transaction), with options.
    ///
    /// # Errors
    ///
    /// As [`transaction`](Self::transaction).
    fn transaction_with<T, E, F>(
        &mut self,
        options: TransactionOptions,
        callback: F,
    ) -> impl Future<Output = Result<T, E>> + Send
    where
        T: Send,
        E: From<Self::Error> + Send,
        F: for<'a> AsyncFnOnce(&'a mut Self::Transaction) -> Result<T, E>
            + TransactionCallback<Self::Transaction, T, E>;
}
