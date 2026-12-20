/// A context capable of executing one or more database operations.
///
/// This is intentionally a marker: capabilities are separate traits and are
/// implemented only where the concrete backend supports them.
pub trait Executor {
    type Error: std::error::Error + Send + Sync + 'static;
}
