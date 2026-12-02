//! Generate secrets and upsert keys into `.env`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::admin_auth::ADMIN_TOKEN_ENV;
use crate::admin_prefix::{ADMIN_API_PREFIX_ENV, AdminApiPrefix, DEFAULT_ADMIN_API_PREFIX};
use crate::install_fs::shop_root;

/// Env path override (defaults to `{root}/.env`).
pub const ENV_FILE_ENV: &str = "RUSTASHOP_ENV_FILE";

/// Postgres DSN key written by install.
pub const DATABASE_URL_ENV: &str = "DATABASE_URL";

/// Serializes tests that mutate process env for install root / env file.
#[cfg(test)]
pub static INSTALL_PROCESS_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Result of a successful install write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallWriteResult {
    /// Opaque admin / API segment.
    pub admin_prefix: String,
    /// Bearer token written for operator API.
    pub admin_token: String,
    /// Absolute path to the env file updated.
    pub env_path: PathBuf,
    /// Postgres DSN written (`DATABASE_URL`).
    pub database_url: String,
}

/// Errors from install env generation / write.
#[derive(Debug, thiserror::Error)]
pub enum InstallEnvError {
    /// Overwrite refused without wipe acknowledgement.
    #[error("admin prefix already set; pass wipe confirmation to overwrite")]
    WipeRequired,
    /// Invalid optional admin folder segment.
    #[error("invalid admin folder: {0}")]
    InvalidPrefix(String),
    /// Missing or invalid database URL / connection fields.
    #[error("invalid database url: {0}")]
    InvalidDatabaseUrl(String),
    /// Filesystem failure.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Discrete fields used to compose a Postgres DSN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseConnectionParams {
    /// Hostname or IP.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Database role.
    pub user: String,
    /// Role password (may be empty).
    pub password: String,
    /// Database name.
    pub database: String,
}

/// Options for [`run_install_write`].
#[derive(Debug, Clone, Default)]
pub struct InstallWriteOptions {
    /// Optional explicit segment; otherwise random opaque.
    pub admin_folder: Option<String>,
    /// Required when `.env` already has a non-default admin prefix.
    pub wipe_confirmed: bool,
    /// Required Postgres DSN written as [`DATABASE_URL_ENV`].
    pub database_url: Option<String>,
}

/// Path to the env file used by install.
#[must_use]
pub fn env_file_path(root: &Path) -> PathBuf {
    std::env::var_os(ENV_FILE_ENV).map_or_else(|| root.join(".env"), PathBuf::from)
}

/// True when an existing env already configures a non-default admin prefix.
#[must_use]
pub fn existing_prefix_needs_wipe(root: &Path) -> bool {
    let path = env_file_path(root);
    let Ok(contents) = fs::read_to_string(&path) else {
        return false;
    };
    matches!(
        read_env_value(&contents, ADMIN_API_PREFIX_ENV),
        Some(value) if !value.is_empty() && value != DEFAULT_ADMIN_API_PREFIX
    )
}

/// Build a `postgres://` DSN from discrete connection fields.
///
/// # Errors
///
/// Returns [`InstallEnvError::InvalidDatabaseUrl`] when a required field is empty or port is `0`.
pub fn compose_database_url(params: &DatabaseConnectionParams) -> Result<String, InstallEnvError> {
    let host = params.host.trim();
    let user = params.user.trim();
    let database = params.database.trim();
    if host.is_empty() {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "host is required".into(),
        ));
    }
    if params.port == 0 {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "port must be non-zero".into(),
        ));
    }
    if user.is_empty() {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "user is required".into(),
        ));
    }
    if database.is_empty() {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "database name is required".into(),
        ));
    }
    let password = encode_userinfo_component(&params.password);
    let user_enc = encode_userinfo_component(user);
    Ok(format!(
        "postgres://{user_enc}:{password}@{host}:{}/{database}",
        params.port
    ))
}

/// Reject empty or non-`postgres` DSNs before write / probe.
///
/// # Errors
///
/// Returns [`InstallEnvError::InvalidDatabaseUrl`] when the URL is missing or malformed.
pub fn validate_database_url(raw: &str) -> Result<String, InstallEnvError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "database_url is required".into(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("postgres://") || lower.starts_with("postgresql://")) {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "must start with postgres:// or postgresql://".into(),
        ));
    }
    if !trimmed.contains('@') {
        return Err(InstallEnvError::InvalidDatabaseUrl(
            "must include userinfo and host".into(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Open a short-lived pool and run `SELECT 1` against `url`.
///
/// # Errors
///
/// Returns a human-readable connection failure message. Without `persist-sqlx`, always errs.
pub async fn probe_database_url(url: &str) -> Result<(), String> {
    let url = validate_database_url(url).map_err(|error| error.to_string())?;
    #[cfg(feature = "persist-sqlx")]
    {
        probe_database_url_inner(&url).await
    }
    #[cfg(not(feature = "persist-sqlx"))]
    {
        probe_database_url_inner(&url)
    }
}

#[cfg(feature = "persist-sqlx")]
async fn probe_database_url_inner(url: &str) -> Result<(), String> {
    use std::time::Duration;

    use sqlx::postgres::PgPoolOptions;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(url)
        .await
        .map_err(|error| error.to_string())?;
    probe_select_one(&pool).await
}

/// Run `SELECT 1` on an open pool (split out so closed-pool tests cover the error path).
#[cfg(feature = "persist-sqlx")]
async fn probe_select_one(pool: &sqlx::PgPool) -> Result<(), String> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(not(feature = "persist-sqlx"))]
fn probe_database_url_inner(_url: &str) -> Result<(), String> {
    Err("database probe requires the persist-sqlx feature".into())
}

/// Generate segment + token and upsert into `.env`.
///
/// # Errors
///
/// Returns [`InstallEnvError`] when wipe is required, the segment or database URL is invalid, or IO fails.
pub fn run_install_write(
    options: &InstallWriteOptions,
) -> Result<InstallWriteResult, InstallEnvError> {
    let root = shop_root();
    if existing_prefix_needs_wipe(&root) && !options.wipe_confirmed {
        return Err(InstallEnvError::WipeRequired);
    }

    let database_url = match &options.database_url {
        Some(raw) => validate_database_url(raw)?,
        None => {
            return Err(InstallEnvError::InvalidDatabaseUrl(
                "database_url is required".into(),
            ));
        }
    };

    let prefix = match &options.admin_folder {
        Some(raw) => AdminApiPrefix::parse(raw).map_err(InstallEnvError::InvalidPrefix)?,
        None => AdminApiPrefix::parse(&random_opaque_segment())
            .map_err(InstallEnvError::InvalidPrefix)?,
    };
    let token = random_opaque_segment();
    let path = env_file_path(&root);
    upsert_env_file(
        &path,
        &[
            (ADMIN_API_PREFIX_ENV, prefix.as_str()),
            (ADMIN_TOKEN_ENV, token.as_str()),
            (DATABASE_URL_ENV, database_url.as_str()),
        ],
    )?;

    // Safety: ASCII keys; generated alphanumeric / validated DSN values.
    unsafe {
        std::env::set_var(ADMIN_API_PREFIX_ENV, prefix.as_str());
        std::env::set_var(ADMIN_TOKEN_ENV, &token);
        std::env::set_var(DATABASE_URL_ENV, &database_url);
    }

    Ok(InstallWriteResult {
        admin_prefix: prefix.as_str().to_owned(),
        admin_token: token,
        env_path: path,
        database_url,
    })
}

fn encode_userinfo_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Cryptographically opaque segment (`[a-z0-9]{20}`).
#[must_use]
pub fn random_opaque_segment() -> String {
    let mut bytes = [0_u8; 20];
    getrandom::fill(&mut bytes).expect("getrandom");
    bytes
        .iter()
        .map(|b| {
            const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
            ALPHABET[usize::from(*b) % ALPHABET.len()] as char
        })
        .collect()
}

fn read_env_value(contents: &str, key: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            return Some(v.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn upsert_env_file(path: &Path, pairs: &[(&str, &str)]) -> Result<(), std::io::Error> {
    let mut contents = if path.exists() {
        fs::read_to_string(path)?
    } else {
        String::new()
    };
    if !contents.is_empty() && !contents.ends_with('\n') {
        contents.push('\n');
    }
    for &(key, value) in pairs {
        contents = upsert_key(&contents, key, value);
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    fs::write(path, contents)?;
    Ok(())
}

fn upsert_key(contents: &str, key: &str, value: &str) -> String {
    let mut out = String::new();
    let mut replaced = false;
    for line in contents.lines() {
        let trimmed = line.trim();
        let existing_key = trimmed.split_once('=').map(|(k, _)| k.trim());
        if existing_key == Some(key) {
            out.push_str(key);
            out.push('=');
            out.push_str(value);
            out.push('\n');
            replaced = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !replaced {
        out.push_str(key);
        out.push('=');
        out.push_str(value);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn upsert_replaces_and_appends() {
        let text = upsert_key("FOO=1\n", "BAR", "2");
        assert!(text.contains("FOO=1"));
        assert!(text.contains("BAR=2"));
        let text2 = upsert_key(&text, "FOO", "9");
        assert!(text2.contains("FOO=9"));
        assert!(!text2.contains("FOO=1"));
    }

    #[test]
    fn write_requires_wipe_when_prefix_set() {
        let _guard = INSTALL_PROCESS_ENV_LOCK.lock().expect("lock");
        let dir = std::env::temp_dir().join(format!("rustashop-env-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let env_path = dir.join(".env");
        fs::write(&env_path, "RUSTASHOP_ADMIN_API_PREFIX=alreadyset1\n").expect("write");
        unsafe {
            std::env::set_var(crate::install_fs::ROOT_ENV, &dir);
            std::env::remove_var(ENV_FILE_ENV);
        }
        let err = run_install_write(&InstallWriteOptions {
            admin_folder: None,
            wipe_confirmed: false,
            database_url: Some(test_database_url()),
        })
        .expect_err("wipe");
        assert!(matches!(err, InstallEnvError::WipeRequired));
        let ok = run_install_write(&InstallWriteOptions {
            admin_folder: Some("newfolderok1".into()),
            wipe_confirmed: true,
            database_url: Some(test_database_url()),
        })
        .expect("write");
        assert_eq!(ok.admin_prefix, "newfolderok1");
        let body = fs::read_to_string(&env_path).expect("read");
        assert!(body.contains("RUSTASHOP_ADMIN_API_PREFIX=newfolderok1"));
        assert!(body.contains("DATABASE_URL=postgres://"));
        unsafe {
            std::env::remove_var(crate::install_fs::ROOT_ENV);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_env_skips_comments_and_blank_lines() {
        let contents = "# comment\n\nFOO=1\nBAR=\"quoted\"\nnotakey\n";
        assert_eq!(read_env_value(contents, "FOO").as_deref(), Some("1"));
        assert_eq!(read_env_value(contents, "BAR").as_deref(), Some("quoted"));
        assert_eq!(read_env_value(contents, "missing"), None);
    }

    #[test]
    fn random_opaque_segment_is_alphanumeric() {
        let segment = random_opaque_segment();
        assert_eq!(segment.len(), 20);
        assert!(segment.chars().all(|c| c.is_ascii_alphanumeric()));
    }

    #[test]
    fn write_generates_prefix_when_unset() {
        let _guard = INSTALL_PROCESS_ENV_LOCK.lock().expect("lock");
        let dir = std::env::temp_dir().join(format!("rustashop-env-gen-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        unsafe {
            std::env::set_var(crate::install_fs::ROOT_ENV, &dir);
            std::env::remove_var(ENV_FILE_ENV);
        }
        let ok = run_install_write(&InstallWriteOptions {
            database_url: Some(test_database_url()),
            ..InstallWriteOptions::default()
        })
        .expect("write");
        assert_eq!(ok.admin_prefix.len(), 20);
        assert_eq!(ok.database_url, test_database_url());
        assert!(existing_prefix_needs_wipe(&dir));
        unsafe {
            std::env::remove_var(crate::install_fs::ROOT_ENV);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_requires_database_url() {
        let _guard = INSTALL_PROCESS_ENV_LOCK.lock().expect("lock");
        let dir = std::env::temp_dir().join(format!("rustashop-env-nodb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        unsafe {
            std::env::set_var(crate::install_fs::ROOT_ENV, &dir);
            std::env::remove_var(ENV_FILE_ENV);
        }
        let err = run_install_write(&InstallWriteOptions::default()).expect_err("db");
        assert!(matches!(err, InstallEnvError::InvalidDatabaseUrl(_)));
        unsafe {
            std::env::remove_var(crate::install_fs::ROOT_ENV);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compose_and_validate_database_url() {
        let url = compose_database_url(&DatabaseConnectionParams {
            host: "127.0.0.1".into(),
            port: 5432,
            user: "rustashop".into(),
            password: "p@ss/word".into(),
            database: "rustashop".into(),
        })
        .expect("compose");
        assert_eq!(
            url,
            "postgres://rustashop:p%40ss%2Fword@127.0.0.1:5432/rustashop"
        );
        assert!(validate_database_url(&url).is_ok());
        assert!(validate_database_url("").is_err());
        assert!(validate_database_url("mysql://x").is_err());
        let missing_at = validate_database_url("postgres://nodb").expect_err("at");
        assert!(matches!(
            missing_at,
            InstallEnvError::InvalidDatabaseUrl(message) if message.contains("userinfo")
        ));
        assert!(
            compose_database_url(&DatabaseConnectionParams {
                host: String::new(),
                port: 5432,
                user: "u".into(),
                password: String::new(),
                database: "d".into(),
            })
            .is_err()
        );
        let port_err = compose_database_url(&DatabaseConnectionParams {
            host: "127.0.0.1".into(),
            port: 0,
            user: "u".into(),
            password: String::new(),
            database: "d".into(),
        })
        .expect_err("port");
        assert!(matches!(
            port_err,
            InstallEnvError::InvalidDatabaseUrl(message) if message.contains("port")
        ));
        let user_err = compose_database_url(&DatabaseConnectionParams {
            host: "127.0.0.1".into(),
            port: 5432,
            user: String::new(),
            password: String::new(),
            database: "d".into(),
        })
        .expect_err("user");
        assert!(matches!(
            user_err,
            InstallEnvError::InvalidDatabaseUrl(message) if message.contains("user")
        ));
        let db_err = compose_database_url(&DatabaseConnectionParams {
            host: "127.0.0.1".into(),
            port: 5432,
            user: "u".into(),
            password: String::new(),
            database: String::new(),
        })
        .expect_err("database");
        assert!(matches!(
            db_err,
            InstallEnvError::InvalidDatabaseUrl(message) if message.contains("database")
        ));
    }

    #[cfg(feature = "persist-sqlx")]
    #[tokio::test]
    async fn probe_select_one_fails_on_closed_pool() {
        use std::time::Duration;

        use sqlx::postgres::PgPoolOptions;

        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("skip: DATABASE_URL is not set");
            return;
        };
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&url)
            .await
            .expect("connect");
        pool.close().await;
        let err = probe_select_one(&pool).await.expect_err("closed");
        assert_ne!(err, "");
    }

    #[test]
    fn existing_prefix_needs_wipe_false_when_missing_or_default() {
        let dir =
            std::env::temp_dir().join(format!("rustashop-env-wipe-false-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        assert!(!existing_prefix_needs_wipe(&dir));
        fs::write(
            dir.join(".env"),
            format!("{ADMIN_API_PREFIX_ENV}={DEFAULT_ADMIN_API_PREFIX}\n"),
        )
        .expect("write");
        assert!(!existing_prefix_needs_wipe(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_install_write_rejects_invalid_folder() {
        let _guard = INSTALL_PROCESS_ENV_LOCK.lock().expect("lock");
        let dir =
            std::env::temp_dir().join(format!("rustashop-env-bad-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        unsafe {
            std::env::set_var(crate::install_fs::ROOT_ENV, &dir);
            std::env::remove_var(ENV_FILE_ENV);
        }
        let err = run_install_write(&InstallWriteOptions {
            admin_folder: Some("carts".into()),
            wipe_confirmed: false,
            database_url: Some(test_database_url()),
        })
        .expect_err("invalid");
        assert!(matches!(err, InstallEnvError::InvalidPrefix(_)));
        unsafe {
            std::env::remove_var(crate::install_fs::ROOT_ENV);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_env_file_creates_parent_and_appends_missing_newline() {
        let dir = std::env::temp_dir().join(format!(
            "rustashop-env-nested-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = dir.join("a").join("b");
        let path = nested.join(".env");
        upsert_env_file(&path, &[("FOO", "1")]).expect("write nested");
        assert!(path.is_file());
        fs::write(&path, "FOO=1").expect("no trailing newline");
        upsert_env_file(&path, &[("BAR", "2")]).expect("append");
        let body = fs::read_to_string(&path).expect("read");
        assert!(body.contains("FOO=1"));
        assert!(body.contains("BAR=2"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_install_write_maps_io_error() {
        let _guard = INSTALL_PROCESS_ENV_LOCK.lock().expect("lock");
        let dir = std::env::temp_dir().join(format!("rustashop-env-io-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let blocker = dir.join("not-a-dir");
        fs::write(&blocker, "x").expect("file");
        let env_path = blocker.join(".env");
        unsafe {
            std::env::set_var(crate::install_fs::ROOT_ENV, &dir);
            std::env::set_var(ENV_FILE_ENV, &env_path);
        }
        let err = run_install_write(&InstallWriteOptions {
            admin_folder: Some("newfolderok1".into()),
            wipe_confirmed: false,
            database_url: Some(test_database_url()),
        })
        .expect_err("io");
        assert!(matches!(err, InstallEnvError::Io(_)));
        unsafe {
            std::env::remove_var(crate::install_fs::ROOT_ENV);
            std::env::remove_var(ENV_FILE_ENV);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn test_database_url() -> String {
        "postgres://rustashop:rustashop@127.0.0.1:5432/rustashop".into()
    }
}
