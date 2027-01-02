//! The tables and statements both adapters are measured with.

// -------------------- Constants --------------------

/// Rows in the `narrow` and `wide` tables, and how many are fetched.
pub const ROWS: [usize; 3] = [1, 100, 10_000];

// -------------------- Placeholders --------------------

/// How a database writes its `n`th placeholder, counting from one.
pub type Placeholder = fn(usize) -> String;

#[cfg(any(
    feature = "sqlx-sqlite",
    feature = "sqlx-mysql",
    feature = "diesel-sqlite",
    feature = "diesel-mysql"
))]
pub fn question_mark(_: usize) -> String {
    "?".to_owned()
}

fn list(count: usize, item: impl Fn(usize) -> String) -> String {
    (1..=count).map(item).collect::<Vec<_>>().join(", ")
}

// -------------------- Statements --------------------

/// Creates and fills the temporary tables.
pub fn schema() -> Vec<String> {
    let rows = ROWS[ROWS.len() - 1];
    let texts = list(10, |i| format!("t{i} VARCHAR(64) NOT NULL"));
    let integers = list(10, |i| format!("i{i} BIGINT NOT NULL"));
    let nullable = list(50, |i| format!("p{i} BIGINT"));

    let mut statements = vec![
        "CREATE TEMPORARY TABLE narrow (id BIGINT PRIMARY KEY, name VARCHAR(64) NOT NULL, \
         score DOUBLE PRECISION NOT NULL)"
            .to_owned(),
        format!("CREATE TEMPORARY TABLE wide ({integers}, {texts})"),
        format!("CREATE TEMPORARY TABLE params ({nullable})"),
    ];

    for start in (1..=rows).step_by(500) {
        let ids = start..(start + 500).min(rows + 1);

        let narrow: Vec<String> = ids
            .clone()
            .map(|id| format!("({id}, 'user {id}', {id}.5)"))
            .collect();
        statements.push(format!("INSERT INTO narrow VALUES {}", narrow.join(", ")));

        let wide: Vec<String> = ids
            .map(|id| {
                let integers = list(10, |_| id.to_string());
                let texts = list(10, |_| format!("'value {id}'"));
                format!("({integers}, {texts})")
            })
            .collect();
        statements.push(format!("INSERT INTO wide VALUES {}", wide.join(", ")));
    }

    statements
}

/// A lookup by primary key with `count` parameters.
pub fn lookup(count: usize, placeholder: Placeholder) -> String {
    match count {
        0 => "SELECT id FROM narrow WHERE id = 1".to_owned(),
        _ => format!(
            "SELECT id FROM narrow WHERE id IN ({})",
            list(count, placeholder)
        ),
    }
}

/// An insert of one row with `count` parameters.
pub fn insert(count: usize, placeholder: Placeholder) -> String {
    match count {
        0 => "INSERT INTO params (p1) VALUES (1)".to_owned(),
        _ => format!(
            "INSERT INTO params ({}) VALUES ({})",
            list(count, |i| format!("p{i}")),
            list(count, placeholder)
        ),
    }
}
