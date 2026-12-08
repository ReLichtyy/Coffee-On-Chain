//! Runtime configuration, read once from the environment at startup.
//!
//! Testnet defaults. The contract ID is also in `frontend/src/config.ts` (the
//! frontend signs against it); if the contract is redeployed, update both.

use std::time::Duration;

use axum::http::HeaderValue;
use thiserror::Error;

const DEFAULT_RPC_URL: &str = "https://soroban-testnet.stellar.org";
const DEFAULT_CONTRACT_ID: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";
/// Deploy ledger of the contract. This file is its only source: the frontend
/// no longer reads events, so it has no start ledger of its own.
const DEFAULT_START_LEDGER: u32 = 6_086_000;
const DEFAULT_DATABASE_URL: &str = "sqlite://coffee.db";
const DEFAULT_PORT: u16 = 8080;
/// Vite dev server and `vite preview` (comma separated, see `parse_origins`).
const DEFAULT_ALLOWED_ORIGIN: &str = "http://localhost:5173,http://localhost:4173";
const DEFAULT_POLL_INTERVAL_SECS: u64 = 5;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{var} has an invalid value {value:?}: {reason}")]
    Invalid {
        var: &'static str,
        value: String,
        reason: String,
    },
    #[error("{var} is not valid unicode")]
    NotUnicode { var: &'static str },
}

#[derive(Debug, Clone)]
pub struct Config {
    pub rpc_url: String,
    pub contract_id: String,
    /// First ledger to index when there is no saved cursor yet.
    pub start_ledger: u32,
    pub database_url: String,
    pub port: u16,
    /// Origins allowed by CORS (comma separated in ALLOWED_ORIGIN).
    pub allowed_origins: Vec<HeaderValue>,
    pub poll_interval: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let contract_id = string_var("CONTRACT_ID", DEFAULT_CONTRACT_ID)?;
        if !is_contract_strkey(&contract_id) {
            return Err(ConfigError::Invalid {
                var: "CONTRACT_ID",
                value: contract_id,
                reason: "expected a contract strkey (C..., 56 chars)".into(),
            });
        }

        let origins_raw = string_var("ALLOWED_ORIGIN", DEFAULT_ALLOWED_ORIGIN)?;
        let allowed_origins = parse_origins(&origins_raw)?;

        let poll_secs: u64 = parsed_var("POLL_INTERVAL_SECS", DEFAULT_POLL_INTERVAL_SECS)?;
        if poll_secs == 0 {
            return Err(ConfigError::Invalid {
                var: "POLL_INTERVAL_SECS",
                value: poll_secs.to_string(),
                reason: "must be at least 1".into(),
            });
        }

        Ok(Self {
            rpc_url: string_var("RPC_URL", DEFAULT_RPC_URL)?,
            contract_id,
            start_ledger: parsed_var("START_LEDGER", DEFAULT_START_LEDGER)?,
            database_url: string_var("DATABASE_URL", DEFAULT_DATABASE_URL)?,
            port: parsed_var("PORT", DEFAULT_PORT)?,
            allowed_origins,
            poll_interval: Duration::from_secs(poll_secs),
        })
    }
}

/// Unset or empty means "use the default".
fn string_var(var: &'static str, default: &str) -> Result<String, ConfigError> {
    match std::env::var(var) {
        Ok(v) if !v.trim().is_empty() => Ok(v.trim().to_string()),
        Ok(_) | Err(std::env::VarError::NotPresent) => Ok(default.to_string()),
        Err(std::env::VarError::NotUnicode(_)) => Err(ConfigError::NotUnicode { var }),
    }
}

fn parsed_var<T>(var: &'static str, default: T) -> Result<T, ConfigError>
where
    T: std::str::FromStr + ToString,
    T::Err: std::fmt::Display,
{
    let raw = string_var(var, &default.to_string())?;
    raw.parse::<T>().map_err(|e| ConfigError::Invalid {
        var,
        value: raw.clone(),
        reason: e.to_string(),
    })
}

fn parse_origins(raw: &str) -> Result<Vec<HeaderValue>, ConfigError> {
    let origins = raw
        .split(',')
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .map(|o| {
            let invalid = |reason: String| ConfigError::Invalid {
                var: "ALLOWED_ORIGIN",
                value: o.to_string(),
                reason,
            };
            check_origin(o).map_err(|reason| invalid(reason.to_string()))?;
            HeaderValue::from_str(o).map_err(|e| invalid(e.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if origins.is_empty() {
        return Err(ConfigError::Invalid {
            var: "ALLOWED_ORIGIN",
            value: raw.to_string(),
            reason: "no origin given".into(),
        });
    }
    Ok(origins)
}

/// An origin as browsers send it: `http(s)://host[:port]`, lowercase, with no
/// path, trailing slash, query or wildcard. CORS compares origins as exact
/// strings, so anything else would never match (and `*` makes the CORS layer
/// panic at startup).
fn check_origin(origin: &str) -> Result<(), &'static str> {
    if origin == "*" {
        return Err("\"*\" is not allowed: list the exact origins");
    }
    let Some(authority) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return Err("expected http://host[:port] or https://host[:port]");
    };
    if authority.is_empty() {
        return Err("missing host");
    }
    if authority.contains(['/', '?', '#']) {
        return Err("an origin has no path, trailing slash, query or fragment");
    }
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | ':' | '[' | ']');
    if !authority.chars().all(allowed) {
        return Err("host must be lowercase letters, digits, '.', '-' and an optional :port (no '*' or '@')");
    }
    Ok(())
}

fn is_contract_strkey(id: &str) -> bool {
    id.len() == 56 && id.starts_with('C') && id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_contract_id_is_a_contract_strkey() {
        assert!(is_contract_strkey(DEFAULT_CONTRACT_ID));
    }

    #[test]
    fn parses_comma_separated_origins() {
        let origins = parse_origins("http://localhost:5173, https://coffee.example").expect("valid origins");
        assert_eq!(origins.len(), 2);
        assert_eq!(origins[1].to_str().expect("ascii origin"), "https://coffee.example");
    }

    #[test]
    fn rejects_empty_origin_list() {
        assert!(parse_origins(" , ").is_err());
    }

    #[test]
    fn accepts_origins_with_ports_and_ipv6() {
        for origin in ["http://localhost:5173", "https://coffee.example", "http://127.0.0.1:8080", "http://[::1]:5173"] {
            assert!(parse_origins(origin).is_ok(), "{origin}");
        }
    }

    #[test]
    fn rejects_origins_cors_cannot_match() {
        // Each of these used to pass config and either panic in
        // `AllowOrigin::list` (`*`) or silently never match a browser origin.
        for origin in [
            "*",
            "http://localhost:5173,*",
            "localhost:5173",
            "ftp://coffee.example",
            "null",
            "https://coffee.example/",
            "https://coffee.example/app",
            "https://coffee.example?x=1",
            "https://*.coffee.example",
            "https://Coffee.example",
            "https://user@coffee.example",
            "https://",
        ] {
            let err = parse_origins(origin).expect_err(origin);
            assert!(err.to_string().starts_with("ALLOWED_ORIGIN has an invalid value"), "{err}");
        }
    }
}
