//! Who holds the server's connections (#318): each process names its own, and the DB pane and
//! `b42 stuck` read how many of `max_connections` are in use.

use sqlx::PgConnection;
use sqlx::postgres::PgConnectOptions;
use std::sync::OnceLock;

static APPLICATION_NAME: OnceLock<String> = OnceLock::new();

/// Say which process this is. Every connection opened from here on carries the name; the
/// first call wins. Only a binary calls this: the tests keep the name of their URL, by which
/// `b42_testdb` finds their connections.
pub fn set_application_name(name: impl Into<String>) {
    let _ = APPLICATION_NAME.set(name.into());
}

/// `options` with the name of this process, if it has said one.
pub fn named(options: PgConnectOptions) -> PgConnectOptions {
    match APPLICATION_NAME.get() {
        Some(name) => options.application_name(name),
        None => options,
    }
}

/// The client connections of the whole server.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Connections {
    /// `max_connections` of the server.
    pub max: i64,
    /// Connections per `application_name`, the most first.
    pub holders: Vec<(String, i64)>,
}

impl Connections {
    pub fn used(&self) -> i64 {
        self.holders.iter().map(|h| h.1).sum()
    }

    /// More than 80 % are in use (`ASSUMPTION`: the threshold).
    pub fn high(&self) -> bool {
        self.used() * 5 > self.max * 4
    }
}

/// Read them.
pub async fn read(conn: &mut PgConnection) -> sqlx::Result<Connections> {
    let max: i64 = sqlx::query_scalar("select current_setting('max_connections')::bigint")
        .fetch_one(&mut *conn)
        .await?;
    let holders = sqlx::query_as(
        "select coalesce(application_name, ''), count(*) from pg_stat_activity \
         where datid is not null and coalesce(backend_type, 'client backend') = 'client backend' \
         group by 1 order by 2 desc, 1",
    )
    .fetch_all(conn)
    .await?;
    Ok(Connections { max, holders })
}

#[cfg(test)]
mod tests {
    use super::Connections;

    #[test]
    fn bug318_connections_are_high_above_80_percent() {
        let at = |used: i64| Connections {
            max: 100,
            holders: vec![("b42d".into(), 10), (String::new(), used - 10)],
        };
        assert_eq!(at(80).used(), 80);
        assert!(!at(80).high());
        assert!(at(81).high());
    }
}
