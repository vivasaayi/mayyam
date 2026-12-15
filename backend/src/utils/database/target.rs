use sea_orm::{
    sqlx::{
        mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
        postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
        ConnectOptions,
    },
    DatabaseConnection, DbErr,
};
use std::time::Duration;

enum Transport {
    Mysql(MySqlSslMode),
    Postgres(PgSslMode),
}

pub(super) struct Endpoint<'a> {
    host: &'a str,
    port: u16,
    transport: Transport,
}

enum Options {
    Mysql(MySqlConnectOptions),
    Postgres(PgConnectOptions),
}

impl<'a> Endpoint<'a> {
    pub(super) fn new(
        engine: &str,
        host: &'a str,
        port: i32,
        ssl: Option<&str>,
    ) -> Result<Self, &'static str> {
        let port = u16::try_from(port)
            .ok()
            .filter(|p| *p != 0)
            .ok_or("Invalid database port")?;
        let host = match host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            Some(addr) if addr.parse::<std::net::Ipv6Addr>().is_ok() => addr,
            _ => host,
        };
        if host.is_empty()
            || host.len() > 253
            || (!host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                && host.parse::<std::net::Ipv6Addr>().is_err())
        {
            return Err("Invalid database host");
        }
        let mode = ssl
            .unwrap_or("prefer")
            .to_ascii_lowercase()
            .replace('_', "-");
        let transport = match engine.to_ascii_lowercase().as_str() {
            "mysql" | "aurora-mysql" => Transport::Mysql(match mode.as_str() {
                "disable" | "disabled" => MySqlSslMode::Disabled,
                "prefer" | "preferred" => MySqlSslMode::Preferred,
                "require" | "required" => MySqlSslMode::Required,
                "verify-ca" => MySqlSslMode::VerifyCa,
                "verify-full" | "verify-identity" => MySqlSslMode::VerifyIdentity,
                _ => return Err("Invalid MySQL TLS mode"),
            }),
            "postgres" | "postgresql" => Transport::Postgres(match mode.as_str() {
                "disable" | "disabled" => PgSslMode::Disable,
                "allow" => PgSslMode::Allow,
                "prefer" | "preferred" => PgSslMode::Prefer,
                "require" | "required" => PgSslMode::Require,
                "verify-ca" => PgSslMode::VerifyCa,
                "verify-full" => PgSslMode::VerifyFull,
                _ => return Err("Invalid PostgreSQL TLS mode"),
            }),
            _ => return Err("Unsupported database type"),
        };
        Ok(Self {
            host,
            port,
            transport,
        })
    }

    fn options(&self, user: Option<&str>, password: &str, db: Option<&str>) -> Options {
        match self.transport {
            Transport::Mysql(mode) => Options::Mysql(
                MySqlConnectOptions::new()
                    .host(self.host)
                    .port(self.port)
                    .username(user.unwrap_or("root"))
                    .password(password)
                    .database(db.unwrap_or("mysql"))
                    .ssl_mode(mode)
                    .disable_statement_logging(),
            ),
            Transport::Postgres(mode) => Options::Postgres(
                PgConnectOptions::new_without_pgpass()
                    .host(self.host)
                    .port(self.port)
                    .username(user.unwrap_or("postgres"))
                    .password(password)
                    .database(db.unwrap_or("postgres"))
                    .ssl_mode(mode)
                    .disable_statement_logging(),
            ),
        }
    }

    pub(super) async fn connect(
        &self,
        user: Option<&str>,
        password: &str,
        db: Option<&str>,
        limit: u32,
    ) -> Result<DatabaseConnection, DbErr> {
        let timeout = Duration::from_secs(10);
        let result = match self.options(user, password, db) {
            Options::Mysql(opts) => MySqlPoolOptions::new()
                .max_connections(limit)
                .acquire_timeout(timeout)
                .connect_with(opts)
                .await
                .map(DatabaseConnection::from),
            Options::Postgres(opts) => PgPoolOptions::new()
                .max_connections(limit)
                .acquire_timeout(timeout)
                .connect_with(opts)
                .await
                .map(DatabaseConnection::from),
        };
        result.map_err(|err| {
            let reason = match err {
                sea_orm::sqlx::Error::Tls(_) => "Database TLS handshake failed",
                sea_orm::sqlx::Error::PoolTimedOut => "Database connection timed out",
                sea_orm::sqlx::Error::Database(_) => "Database rejected connection",
                _ => "Database connection failed",
            };
            DbErr::Custom(reason.into())
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_hosts_and_ports_before_dialing() {
        for host in [
            "",
            "db:4000",
            "/tmp/socket",
            "db?sslmode=disable",
            "db@other",
            "db\n",
        ] {
            assert!(Endpoint::new("mysql", host, 3306, None).is_err());
        }
        for port in [-1, 0, 65536] {
            assert!(Endpoint::new("postgres", "db", port, None).is_err());
        }
        assert!(Endpoint::new("postgresql", "::1", 5432, None).is_ok());
    }

    #[test]
    fn honors_tls_policy_and_literal_credentials() {
        let mysql = Endpoint::new("Aurora-MySQL", "db", 3306, Some("require")).unwrap();
        let Options::Mysql(opts) = mysql.options(Some("user@x"), "p:/?#%", Some("db?x")) else {
            panic!()
        };
        assert!(matches!(opts.get_ssl_mode(), MySqlSslMode::Required));
        assert_eq!(opts.get_username(), "user@x");
        assert_eq!(opts.get_database(), Some("db?x"));
        let pg = Endpoint::new("postgres", "[::1]", 5432, Some("verify-full")).unwrap();
        let Options::Postgres(opts) = pg.options(None, "p", None) else {
            panic!()
        };
        assert!(matches!(opts.get_ssl_mode(), PgSslMode::VerifyFull));
        assert_eq!(opts.get_host(), "::1");
        for engine in ["mysql", "postgres"] {
            assert!(Endpoint::new(engine, "db", 3306, Some("unknown")).is_err());
        }
        assert!(Endpoint::new("redis", "db", 6379, None).is_err());
    }
}
