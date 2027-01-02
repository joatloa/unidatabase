//! Where the tests find their databases.

/// Reads a server URL. Returns `None` to skip the test locally; panics in CI.
pub fn server_url(variable: &str) -> Option<String> {
    let url = std::env::var(variable).ok();

    if url.is_none() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{variable} must be set in CI"
        );
        eprintln!("skipping test: {variable} is not set");
    }

    url
}

/// The path of a new, empty SQLite database file.
pub fn sqlite_file(name: &str) -> String {
    let path = format!("{}/{name}.db", env!("CARGO_TARGET_TMPDIR"));

    // Left over from an earlier run.
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }

    path
}
