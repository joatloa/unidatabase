//! What the `strict` feature rejects.

use unidatabase::{Insertable, MySql, Postgres};
use uniquery::Insert;

#[test]
fn unsupported_clauses_are_rejected() {
    let insert = || {
        Insert::into("users")
            .columns("name")
            .values("Ada")
            .returning("id")
    };

    assert!(Insertable::<Postgres>::into_compiled(insert()).is_ok());

    let error = Insertable::<MySql>::into_compiled(insert()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("RETURNING is not supported by MySQL"),
        "{error}"
    );
}
