//! Queries: search, insert, update, delete and merge.

use std::future::Future;

use async_stream::try_stream;
use futures_core::Stream;

use crate::{
    DecodeError,
    interface::{
        CompileError, Compiled, Context, DeleteResult, Driver, DynamicRow, FromRow, InsertResult,
        MergeResult, SupportsMerge, SupportsReturning, Target, UpdateResult, at_most_one,
        exactly_one,
    },
};

/// Converts fetched rows into the requested type.
pub(super) fn decode<R: FromRow, E: From<DecodeError>>(rows: Vec<DynamicRow>) -> Result<Vec<R>, E> {
    rows.into_iter()
        .map(|row| R::from_row(row).map_err(E::from))
        .collect()
}

// -------------------- Search --------------------

/// Runs statements that read rows.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSearch, SqlTarget, params};
///
/// async fn name_of<D>(db: &mut D, id: i64) -> Result<Vec<(String,)>, D::Error>
/// where
///     D: ExecuteSearch,
///     D::Target: SqlTarget,
/// {
///     db.execute_search(("SELECT name FROM users WHERE id = $1", params![id]))
///         .await
/// }
/// ```
pub trait ExecuteSearch: Context {
    /// Runs the statement and converts every row into `R`.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails or a row is not an `R`.
    fn execute_search<R: FromRow>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send;

    /// Runs a statement that returns exactly one row, such as an aggregate.
    ///
    /// # Errors
    ///
    /// As [`execute_search`](Self::execute_search), and if there is no row or
    /// more than one.
    fn execute_search_one<R: FromRow + Send>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<R, Self::Error>> + Send {
        let statement = statement.into();
        async move { Ok(exactly_one(self.execute_search(statement).await?)?) }
    }

    /// Runs a statement that returns one row or none, such as a lookup by key.
    ///
    /// # Errors
    ///
    /// As [`execute_search`](Self::execute_search), and if there is more than
    /// one row.
    fn execute_search_optional<R: FromRow + Send>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<Option<R>, Self::Error>> + Send {
        let statement = statement.into();
        async move { Ok(at_most_one(self.execute_search(statement).await?)?) }
    }

    /// Runs the statement and converts its rows one by one, for results that are
    /// too large to hold in memory.
    ///
    /// The executor stays busy until the stream ends or is dropped, and a pool
    /// lends it one connection for that time. Diesel's SQLite adapter still loads
    /// every row first.
    ///
    /// ```
    /// use std::pin::pin;
    ///
    /// use futures_util::TryStreamExt;
    /// use unidatabase::{ExecuteSearch, SqlTarget};
    ///
    /// async fn print_names<D>(db: &mut D) -> Result<(), D::Error>
    /// where
    ///     D: ExecuteSearch,
    ///     D::Target: SqlTarget,
    /// {
    ///     let mut names = pin!(db.execute_search_stream::<(String,)>("SELECT name FROM users"));
    ///     while let Some((name,)) = names.try_next().await? {
    ///         println!("{name}");
    ///     }
    ///     Ok(())
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// The stream ends after its first error: the statement failed, or a row is
    /// not an `R`.
    fn execute_search_stream<R: FromRow + Send>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Stream<Item = Result<R, Self::Error>> + Send;
}

impl<D: Driver> ExecuteSearch for D {
    fn execute_search<R: FromRow>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send {
        let statement = statement.into();
        async move { decode(self.fetch(statement).await?) }
    }

    fn execute_search_stream<R: FromRow + Send>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Stream<Item = Result<R, Self::Error>> + Send {
        let statement = statement.into();
        try_stream! {
            for await row in self.fetch_stream(statement) {
                yield R::from_row(row?)?;
            }
        }
    }
}

/// A query that reads rows from a database of kind `T`.
///
/// # Examples
///
/// A custom query type:
///
/// ```
/// use unidatabase::{CompileError, Searchable, SqlTarget, Statement, params};
///
/// struct UserById(i64);
///
/// impl<T: SqlTarget> Searchable<T> for UserById {
///     fn into_compiled(self) -> Result<Statement, CompileError> {
///         let placeholder = match T::DIALECT {
///             unidatabase::Dialect::Postgres => "$1",
///             _ => "?",
///         };
///         let sql = format!("SELECT * FROM users WHERE id = {placeholder}");
///         Ok(Statement::new(sql, params![self.0]))
///     }
/// }
/// ```
pub trait Searchable<T: Target>: Sized {
    /// Compiles the query for `T`.
    ///
    /// # Errors
    ///
    /// Fails if the query cannot be expressed for `T`.
    fn into_compiled(self) -> Result<T::Compiled, CompileError>;

    /// Like [`into_compiled`](Self::into_compiled), taking the target from
    /// `executor`. Use it to compile first and execute afterwards.
    ///
    /// # Errors
    ///
    /// Fails if the statement cannot be expressed for `T`.
    fn compile_for(
        self,
        _executor: &(impl Context<Target = T> + ?Sized),
    ) -> Result<T::Compiled, CompileError> {
        self.into_compiled()
    }

    /// Compiles the query and runs it on `executor`.
    ///
    /// # Errors
    ///
    /// Fails if compilation, execution or row conversion fails.
    fn execute<R: FromRow, E: ExecuteSearch<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Future<Output = Result<Vec<R>, E::Error>> + Send {
        let compiled = self.into_compiled();
        async move { executor.execute_search(compiled?).await }
    }

    /// Like [`execute`](Self::execute), for a query that returns exactly one
    /// row.
    ///
    /// # Errors
    ///
    /// As [`execute`](Self::execute), and if there is no row or more than one.
    fn execute_one<R: FromRow + Send, E: ExecuteSearch<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Future<Output = Result<R, E::Error>> + Send {
        let compiled = self.into_compiled();
        async move { executor.execute_search_one(compiled?).await }
    }

    /// Like [`execute`](Self::execute), for a query that returns one row or
    /// none.
    ///
    /// # Errors
    ///
    /// As [`execute`](Self::execute), and if there is more than one row.
    fn execute_optional<R: FromRow + Send, E: ExecuteSearch<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Future<Output = Result<Option<R>, E::Error>> + Send {
        let compiled = self.into_compiled();
        async move { executor.execute_search_optional(compiled?).await }
    }

    /// Like [`execute`](Self::execute), but returns the rows one by one. See
    /// [`ExecuteSearch::execute_search_stream`].
    ///
    /// # Errors
    ///
    /// The stream ends after its first error, which can be any of
    /// [`execute`](Self::execute).
    fn execute_stream<R: FromRow + Send, E: ExecuteSearch<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Stream<Item = Result<R, E::Error>> + Send {
        let compiled = self.into_compiled();
        try_stream! {
            for await row in executor.execute_search_stream::<R>(compiled?) {
                yield row?;
            }
        }
    }
}

// -------------------- Writes --------------------

/// Defines the executor and input traits of a statement that changes rows.
macro_rules! write_capability {
    (
        $(#[$executor_doc:meta])* executor $Executor:ident,
        $(#[$input_doc:meta])* input $Input:ident,
        run $execute:ident, returning $returning:ident,
        primitive $primitive:ident, result $Output:ty, wrap $wrap:expr
        $(, requires $Feature:ident)?
    ) => {
        $(#[$executor_doc])*
        pub trait $Executor: Context {
            /// Runs the statement and reports what changed. Rows produced by a
            /// `RETURNING` clause are discarded.
            ///
            /// # Errors
            ///
            /// Fails if the statement fails.
            fn $execute(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<$Output, Self::Error>> + Send;

            /// Runs a statement with a `RETURNING` clause and converts every
            /// returned row into `R`.
            ///
            /// # Errors
            ///
            /// Fails if the statement fails or a row is not an `R`. The
            /// statement has already taken effect when conversion fails, unless
            /// it ran in a transaction that is rolled back.
            fn $returning<R: FromRow>(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send
            where
                Self::Target: SupportsReturning;
        }

        impl<D: Driver> $Executor for D
        $(where D::Target: $Feature)?
        {
            fn $execute(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<$Output, Self::Error>> + Send {
                let statement = statement.into();
                async move { self.$primitive(statement).await.map($wrap) }
            }

            fn $returning<R: FromRow>(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send
            where
                Self::Target: SupportsReturning,
            {
                let statement = statement.into();
                async move { decode(self.fetch(statement).await?) }
            }
        }

        $(#[$input_doc])*
        pub trait $Input<T: Target>: Sized {
            /// Compiles the statement for `T`.
            ///
            /// # Errors
            ///
            /// Fails if the statement cannot be expressed for `T`.
            fn into_compiled(self) -> Result<T::Compiled, CompileError>;

            /// Like [`into_compiled`](Self::into_compiled), taking the target from
            /// `executor`. Use it to compile first and execute afterwards.
            ///
            /// # Errors
            ///
            /// Fails if the statement cannot be expressed for `T`.
            fn compile_for(
                self,
                _executor: &(impl Context<Target = T> + ?Sized),
            ) -> Result<T::Compiled, CompileError> {
                self.into_compiled()
            }

            /// Compiles the statement and runs it on `executor`.
            ///
            /// # Errors
            ///
            /// Fails if compilation or execution fails.
            fn execute<E: $Executor<Target = T>>(
                self,
                executor: &mut E,
            ) -> impl Future<Output = Result<$Output, E::Error>> + Send {
                let compiled = self.into_compiled();
                async move { executor.$execute(compiled?).await }
            }

            /// Compiles the statement, runs it on `executor` and returns the
            /// rows of its `RETURNING` clause.
            ///
            /// # Errors
            ///
            /// Fails if compilation, execution or row conversion fails.
            fn execute_returning<R: FromRow, E: $Executor<Target = T>>(
                self,
                executor: &mut E,
            ) -> impl Future<Output = Result<Vec<R>, E::Error>> + Send
            where
                T: SupportsReturning,
            {
                let compiled = self.into_compiled();
                async move { executor.$returning(compiled?).await }
            }
        }
    };
}

write_capability! {
    /// Runs `INSERT` statements.
    ///
    /// # Generated ids
    ///
    /// [`InsertResult`] only counts rows. To read an id the database
    /// generates, return it from the statement with `RETURNING`:
    ///
    /// ```
    /// use unidatabase::{ExecuteInsert, Postgres, params};
    ///
    /// async fn create<D>(db: &mut D, name: &str) -> Result<Vec<(i64,)>, D::Error>
    /// where
    ///     D: ExecuteInsert<Target = Postgres>,
    /// {
    ///     let sql = "INSERT INTO users (name) VALUES ($1) RETURNING id";
    ///     db.execute_insert_returning((sql, params![name])).await
    /// }
    /// ```
    ///
    /// MySQL has no `RETURNING`, so this does not compile for it:
    ///
    /// ```compile_fail
    /// use unidatabase::{ExecuteInsert, MySql};
    ///
    /// async fn create<D>(db: &mut D) -> Result<Vec<(i64,)>, D::Error>
    /// where
    ///     D: ExecuteInsert<Target = MySql>,
    /// {
    ///     db.execute_insert_returning("INSERT INTO users () VALUES () RETURNING id").await
    /// }
    /// ```
    ///
    /// Ask with `LAST_INSERT_ID()` on the same
    /// connection, which a transaction guarantees even on a pool:
    ///
    /// ```
    /// use unidatabase::{ExecuteInsert, ExecuteSearch, MySql, Transactionable, params};
    ///
    /// async fn create<D>(db: &mut D, name: String) -> Result<i64, D::Error>
    /// where
    ///     D: Transactionable<Target = MySql>,
    ///     D::Transaction: ExecuteInsert + ExecuteSearch,
    /// {
    ///     db.transaction(async move |tx| {
    ///         let sql = "INSERT INTO users (name) VALUES (?)";
    ///         tx.execute_insert((sql, params![name])).await?;
    ///         let (id,) = tx.execute_search_one("SELECT LAST_INSERT_ID()").await?;
    ///         Ok(id)
    ///     })
    ///     .await
    /// }
    /// ```
    ///
    /// `LAST_INSERT_ID()` only changes when `AUTO_INCREMENT` generates a
    /// value. After a statement that generates none, it still holds an older
    /// id, so check `rows_affected` if the insert can skip or update a row.
    executor ExecuteInsert,
    /// A statement that inserts rows into a database of kind `T`.
    input Insertable,
    run execute_insert, returning execute_insert_returning,
    primitive run, result InsertResult,
    wrap |rows_affected| InsertResult { rows_affected }
}

write_capability! {
    /// Runs `UPDATE` statements.
    executor ExecuteUpdate,
    /// A statement that updates rows in a database of kind `T`.
    input Updatable,
    run execute_update, returning execute_update_returning,
    primitive run, result UpdateResult,
    wrap |rows_affected| UpdateResult { rows_affected }
}

write_capability! {
    /// Runs `DELETE` statements.
    executor ExecuteDelete,
    /// A statement that deletes rows from a database of kind `T`.
    input Deletable,
    run execute_delete, returning execute_delete_returning,
    primitive run, result DeleteResult,
    wrap |rows_affected| DeleteResult { rows_affected }
}

write_capability! {
    /// Runs `MERGE` statements.
    ///
    /// Drivers have this capability only if their target is
    /// [`SupportsMerge`]:
    ///
    /// ```compile_fail
    /// use unidatabase::{ExecuteMerge, Sqlite};
    ///
    /// fn needs_merge<D: ExecuteMerge>() {}
    ///
    /// fn check<D: unidatabase::Driver<Target = Sqlite>>() {
    ///     needs_merge::<D>();
    /// }
    /// ```
    executor ExecuteMerge,
    /// A `MERGE` statement for a database of kind `T`.
    input Mergeable,
    run execute_merge, returning execute_merge_returning,
    primitive run, result MergeResult,
    wrap |rows_affected| MergeResult { rows_affected },
    requires SupportsMerge
}
