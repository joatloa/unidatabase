//! Capability registration for Diesel Async execution contexts.

/// Registers execution, raw-SQL, pool and transaction traits for one backend's
/// concrete connection, pooled connection and pool types.
macro_rules! impl_diesel_contexts {
    (
        backend: $backend:ty,
        error: $error:ty,
        raw: $raw:ty,
        object: $object:ty,
        pool: $pool:ty,
        search: $search:path,
        execute: $execute:path,
        execute_raw: $execute_raw:path $(,)?
    ) => {
        #[::async_trait::async_trait]
        impl $crate::adapters::common::AdapterRunner for $raw {
            type Error = $error;

            async fn run_search(
                &mut self,
                node: ::uniquery::node::query::SelectQueryNode,
            ) -> ::core::result::Result<Vec<$crate::DynamicRow>, Self::Error> {
                $search(self, node).await
            }

            async fn run_execute(
                &mut self,
                node: ::uniquery::node::OperationNode,
                want_insert_id: bool,
            ) -> ::core::result::Result<$crate::adapters::common::ExecOutcome, Self::Error> {
                $execute(self, node, want_insert_id).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::adapters::common::AdapterRunner for $object {
            type Error = $error;

            async fn run_search(
                &mut self,
                node: ::uniquery::node::query::SelectQueryNode,
            ) -> ::core::result::Result<Vec<$crate::DynamicRow>, Self::Error> {
                $search(&mut **self, node).await
            }

            async fn run_execute(
                &mut self,
                node: ::uniquery::node::OperationNode,
                want_insert_id: bool,
            ) -> ::core::result::Result<$crate::adapters::common::ExecOutcome, Self::Error> {
                $execute(&mut **self, node, want_insert_id).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::adapters::common::AdapterRunner for $pool {
            type Error = $error;

            async fn run_search(
                &mut self,
                node: ::uniquery::node::query::SelectQueryNode,
            ) -> ::core::result::Result<Vec<$crate::DynamicRow>, Self::Error> {
                let mut connection = self.get().await.map_err(|error| {
                    <$backend as $crate::adapters::diesel::common::DieselBackend>::pool_error(
                        error.to_string(),
                    )
                })?;
                $search(&mut *connection, node).await
            }

            async fn run_execute(
                &mut self,
                node: ::uniquery::node::OperationNode,
                want_insert_id: bool,
            ) -> ::core::result::Result<$crate::adapters::common::ExecOutcome, Self::Error> {
                let mut connection = self.get().await.map_err(|error| {
                    <$backend as $crate::adapters::diesel::common::DieselBackend>::pool_error(
                        error.to_string(),
                    )
                })?;
                $execute(&mut *connection, node, want_insert_id).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::capabilities::RawExecutable for $raw {
            type Error = $error;

            async fn execute_raw(&mut self, sql: &str) -> ::core::result::Result<u64, Self::Error> {
                $execute_raw(self, sql).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::capabilities::RawExecutable for $object {
            type Error = $error;

            async fn execute_raw(&mut self, sql: &str) -> ::core::result::Result<u64, Self::Error> {
                $execute_raw(&mut **self, sql).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::capabilities::RawExecutable for $pool {
            type Error = $error;

            async fn execute_raw(&mut self, sql: &str) -> ::core::result::Result<u64, Self::Error> {
                let mut connection = self.get().await.map_err(|error| {
                    <$backend as $crate::adapters::diesel::common::DieselBackend>::pool_error(
                        error.to_string(),
                    )
                })?;
                $execute_raw(&mut *connection, sql).await
            }
        }

        #[::async_trait::async_trait]
        impl $crate::Poolable for $pool {
            type Connection = $object;
            type Error = $error;

            async fn acquire(&self) -> ::core::result::Result<Self::Connection, Self::Error> {
                self.get().await.map_err(|error| {
                    <$backend as $crate::adapters::diesel::common::DieselBackend>::pool_error(
                        error.to_string(),
                    )
                })
            }
        }

        #[::async_trait::async_trait]
        impl $crate::Transactionable for $pool {
            type Error = $error;
            type Transaction = $raw;

            async fn transaction<T, F>(
                &mut self,
                callback: F,
            ) -> ::core::result::Result<T, Self::Error>
            where
                T: Send,
                F: Send
                    + for<'a> FnOnce(
                        &'a mut Self::Transaction,
                    )
                        -> $crate::contexts::TransactionFuture<'a, T, Self::Error>,
            {
                use ::diesel_async::AsyncConnection as _;

                let mut connection = self.get().await.map_err(|error| {
                    <$backend as $crate::adapters::diesel::common::DieselBackend>::pool_error(
                        error.to_string(),
                    )
                })?;
                (&mut *connection)
                    .transaction(async move |raw| callback(raw).await)
                    .await
            }
        }
    };
}

/// Registers the base query and schema capabilities for every Diesel context
/// type of one backend.
macro_rules! impl_diesel_capabilities {
    ($raw:ty, $object:ty, $pool:ty, $error:ty $(,)?) => {
        $crate::adapters::common::impl_adapter_capabilities!([impl] $raw, $error);
        $crate::adapters::common::impl_adapter_capabilities!([impl] $object, $error);
        $crate::adapters::common::impl_adapter_capabilities!([impl] $pool, $error);
    };
}

pub(crate) use impl_diesel_capabilities;
pub(crate) use impl_diesel_contexts;
