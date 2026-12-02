//! CLI: write opaque admin segment + token + `DATABASE_URL` into `.env`.

use rustashop_api::{
    DatabaseConnectionParams, INSTALL_DIR_NAME, INSTALL_OFF_DIR_NAME, InstallWriteOptions,
    compose_database_url, run_install_write,
};

fn main() {
    let mut wipe = false;
    let mut admin_folder: Option<String> = None;
    let mut database_url: Option<String> = None;
    let mut db_host: Option<String> = None;
    let mut db_port: Option<u16> = None;
    let mut db_user: Option<String> = None;
    let mut db_password: Option<String> = None;
    let mut db_name: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--i-understand-wipe-files-and-db" => wipe = true,
            "--admin-folder" => {
                admin_folder = args.next();
            }
            "--database-url" => {
                database_url = args.next();
            }
            "--db-host" => {
                db_host = args.next();
            }
            "--db-port" => {
                let Some(raw) = args.next() else {
                    eprintln!("--db-port requires a value");
                    std::process::exit(2);
                };
                match raw.parse::<u16>() {
                    Ok(port) => db_port = Some(port),
                    Err(_) => {
                        eprintln!("invalid --db-port: {raw}");
                        std::process::exit(2);
                    }
                }
            }
            "--db-user" => {
                db_user = args.next();
            }
            "--db-password" => {
                db_password = args.next();
            }
            "--db-name" => {
                db_name = args.next();
            }
            "-h" | "--help" => {
                print_help();
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                print_help();
                std::process::exit(2);
            }
        }
    }

    let database_url = match resolve_cli_database_url(
        database_url,
        db_host,
        db_port,
        db_user,
        db_password,
        db_name,
    ) {
        Ok(url) => url,
        Err(message) => {
            eprintln!("{message}");
            print_help();
            std::process::exit(2);
        }
    };

    match run_install_write(&InstallWriteOptions {
        admin_folder,
        wipe_confirmed: wipe,
        database_url: Some(database_url),
    }) {
        Ok(result) => {
            println!("Wrote {}", result.env_path.display());
            println!("RUSTASHOP_ADMIN_API_PREFIX={}", result.admin_prefix);
            println!("RUSTASHOP_ADMIN_API_TOKEN={}", result.admin_token);
            println!("DATABASE_URL={}", result.database_url);
            println!("Next: mv {INSTALL_DIR_NAME} {INSTALL_OFF_DIR_NAME}");
        }
        Err(error) => {
            eprintln!("{error}");
            if error.to_string().contains("wipe") {
                eprintln!("Re-run with --i-understand-wipe-files-and-db");
            }
            std::process::exit(1);
        }
    }
}

fn resolve_cli_database_url(
    database_url: Option<String>,
    db_host: Option<String>,
    db_port: Option<u16>,
    db_user: Option<String>,
    db_password: Option<String>,
    db_name: Option<String>,
) -> Result<String, String> {
    if let Some(url) = database_url.filter(|value| !value.trim().is_empty()) {
        return Ok(url);
    }
    let Some(host) = db_host.filter(|value| !value.trim().is_empty()) else {
        return Err(
            "pass --database-url or --db-host/--db-user/--db-name (and optional --db-port/--db-password)"
                .into(),
        );
    };
    let Some(user) = db_user.filter(|value| !value.trim().is_empty()) else {
        return Err("--db-user is required when composing DATABASE_URL".into());
    };
    let Some(name) = db_name.filter(|value| !value.trim().is_empty()) else {
        return Err("--db-name is required when composing DATABASE_URL".into());
    };
    compose_database_url(&DatabaseConnectionParams {
        host,
        port: db_port.unwrap_or(5432),
        user,
        password: db_password.unwrap_or_default(),
        database: name,
    })
    .map_err(|error| error.to_string())
}

fn print_help() {
    eprintln!(
        "rustashop-install [--admin-folder SEG] [--database-url URL | --db-host H --db-user U --db-name N [--db-port P] [--db-password P]] [--i-understand-wipe-files-and-db]\n\
         Writes RUSTASHOP_ADMIN_API_PREFIX, RUSTASHOP_ADMIN_API_TOKEN, and DATABASE_URL into .env\n\
         After success: mv {INSTALL_DIR_NAME} {INSTALL_OFF_DIR_NAME}"
    );
}
