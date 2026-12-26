//! Schema statements. Each has its own pair of traits, so that code can ask
//! for exactly the changes it makes.

use std::future::Future;

use crate::interface::{
    CompileError, Compiled, Context, Driver, SupportsMaterializedViews, SupportsSchemas,
    SupportsTypes, Target,
};

/// Defines the executor and input traits of a statement that returns nothing.
macro_rules! schema_capability {
    ($sql:literal: $Executor:ident / $Input:ident, $execute:ident $(, requires $Feature:ident)?) => {
        #[doc = concat!("Runs `", $sql, "` statements.")]
        $(#[doc = concat!("\n\nDrivers have this capability only if their target is [`", stringify!($Feature), "`].")])?
        pub trait $Executor: Context {
            #[doc = concat!("Runs the `", $sql, "` statement.")]
            ///
            /// # Errors
            ///
            /// Fails if the statement fails.
            fn $execute(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<(), Self::Error>> + Send;
        }

        impl<D: Driver> $Executor for D
        $(where D::Target: $Feature)?
        {
            fn $execute(
                &mut self,
                statement: impl Into<Compiled<Self>> + Send,
            ) -> impl Future<Output = Result<(), Self::Error>> + Send {
                let statement = statement.into();
                async move { self.run(statement).await.map(|_| ()) }
            }
        }

        #[doc = concat!("A `", $sql, "` statement for a database of kind `T`.")]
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
            ) -> impl Future<Output = Result<(), E::Error>> + Send {
                let compiled = self.into_compiled();
                async move { executor.$execute(compiled?).await }
            }
        }
    };
}

// -------------------- Tables --------------------

schema_capability!("CREATE TABLE": ExecuteCreateTable / TableCreatable, execute_create_table);
schema_capability!("DROP TABLE": ExecuteDropTable / TableDroppable, execute_drop_table);
schema_capability!("ALTER TABLE": ExecuteAlterTable / TableAlterable, execute_alter_table);

// -------------------- Indexes --------------------

schema_capability!("CREATE INDEX": ExecuteCreateIndex / IndexCreatable, execute_create_index);
schema_capability!("DROP INDEX": ExecuteDropIndex / IndexDroppable, execute_drop_index);

// -------------------- Views --------------------

schema_capability!("CREATE VIEW": ExecuteCreateView / ViewCreatable, execute_create_view);
schema_capability!("DROP VIEW": ExecuteDropView / ViewDroppable, execute_drop_view);
schema_capability!("REFRESH MATERIALIZED VIEW": ExecuteRefreshMaterializedView / MaterializedViewRefreshable, execute_refresh_materialized_view, requires SupportsMaterializedViews);

// -------------------- Schemas --------------------

schema_capability!("CREATE SCHEMA": ExecuteCreateSchema / SchemaCreatable, execute_create_schema, requires SupportsSchemas);
schema_capability!("DROP SCHEMA": ExecuteDropSchema / SchemaDroppable, execute_drop_schema, requires SupportsSchemas);

// -------------------- Types --------------------

schema_capability!("CREATE TYPE": ExecuteCreateType / TypeCreatable, execute_create_type, requires SupportsTypes);
schema_capability!("DROP TYPE": ExecuteDropType / TypeDroppable, execute_drop_type, requires SupportsTypes);
schema_capability!("ALTER TYPE": ExecuteAlterType / TypeAlterable, execute_alter_type, requires SupportsTypes);
