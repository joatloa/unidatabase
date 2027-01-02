//! SQL that is not tied to one kind of operation.

use std::future::Future;

use super::query::decode;
use crate::interface::{CompileError, Compiled, Context, Driver, FromRow, SqlTarget, Statement};

// -------------------- Execute SQL --------------------

/// Runs arbitrary SQL, with bound parameters.
///
/// Use it for anything without a more specific capability, such as `PRAGMA`
/// settings.
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, SqlTarget, params};
///
/// async fn archive<D>(db: &mut D, year: i32) -> Result<u64, D::Error>
/// where
///     D: ExecuteSql,
///     D::Target: SqlTarget,
/// {
///     db.execute_sql(("CALL archive_orders(?)", params![year])).await
/// }
/// ```
pub trait ExecuteSql: Context {
    /// Runs the statement and returns the number of affected rows.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails.
    fn execute_sql(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<u64, Self::Error>> + Send;

    /// Runs the statement and converts every row it produces into `R`.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails or a row is not an `R`.
    fn execute_sql_returning<R: FromRow>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send;
}

impl<D> ExecuteSql for D
where
    D: Driver,
    D::Target: SqlTarget,
{
    fn execute_sql(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<u64, Self::Error>> + Send {
        let statement = statement.into();
        self.run(statement)
    }

    fn execute_sql_returning<R: FromRow>(
        &mut self,
        statement: impl Into<Compiled<Self>> + Send,
    ) -> impl Future<Output = Result<Vec<R>, Self::Error>> + Send {
        let statement = statement.into();
        async move { decode(self.fetch(statement).await?) }
    }
}

// -------------------- Sqlable --------------------

/// SQL that can be run on a database of kind `T` through [`ExecuteSql`].
///
/// # Examples
///
/// ```
/// use unidatabase::{ExecuteSql, Sqlable, SqlTarget, Statement};
///
/// async fn enable_foreign_keys<D>(db: &mut D) -> Result<u64, D::Error>
/// where
///     D: ExecuteSql,
///     D::Target: SqlTarget,
/// {
///     Statement::from("PRAGMA foreign_keys = ON").execute(db).await
/// }
/// ```
pub trait Sqlable<T: SqlTarget>: Sized {
    /// Produces the statement for `T`.
    ///
    /// # Errors
    ///
    /// Fails if the input cannot be expressed for `T`.
    fn into_compiled(self) -> Result<Statement, CompileError>;

    /// Like [`into_compiled`](Self::into_compiled), taking the target from
    /// `executor`. Use it to compile first and execute afterwards.
    ///
    /// # Errors
    ///
    /// Fails if the statement cannot be expressed for `T`.
    fn compile_for(
        self,
        _executor: &(impl Context<Target = T> + ?Sized),
    ) -> Result<Statement, CompileError> {
        self.into_compiled()
    }

    /// Compiles and runs on `executor`, returning the affected row count.
    ///
    /// # Errors
    ///
    /// Fails if compilation or execution fails.
    fn execute<E: ExecuteSql<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Future<Output = Result<u64, E::Error>> + Send {
        let compiled = self.into_compiled();
        async move { executor.execute_sql(compiled?).await }
    }

    /// Compiles and runs on `executor`, returning the produced rows.
    ///
    /// # Errors
    ///
    /// Fails if compilation, execution or row conversion fails.
    fn execute_returning<R: FromRow, E: ExecuteSql<Target = T>>(
        self,
        executor: &mut E,
    ) -> impl Future<Output = Result<Vec<R>, E::Error>> + Send {
        let compiled = self.into_compiled();
        async move { executor.execute_sql_returning(compiled?).await }
    }
}

impl<T: SqlTarget> Sqlable<T> for Statement {
    fn into_compiled(self) -> Result<Statement, CompileError> {
        Ok(self)
    }
}
