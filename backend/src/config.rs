//! Runtime configuration, read once from the environment at startup.
//!
//! Testnet defaults. The contract ID is also in `frontend/src/config.ts` (the
//! frontend signs against it); if the contract is redeployed, update both.

use std::fmt;
use std::time::Duration;

use axum::http::HeaderValue;
use thiserror::Error;

use crate::stellar::account_public_key;
use crate::stellar_tx::{PlatformKey, TESTNET_PASSPHRASE};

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
/// Trustless Work API on testnet (https://docs.trustlesswork.com/trustless-work/api-rest/introduction).
const DEFAULT_TW_API_URL: &str = "https://dev.api.trustlesswork.com";
/// Circle's USDC issuer on testnet. Same value as `USDC_ISSUER` in
/// `frontend/src/config.ts`: the escrow must hold the asset people pay with.
const DEFAULT_USDC_ISSUER: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";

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
    /// Trustless Work goals: on only when their API key and platform keys
    /// are set. Off, the rest of the backend runs as before.
    pub goals: GoalsSetting,
}

/// Whether the goals module can talk to Trustless Work and sign platform
/// steps. A missing or invalid goals variable never stops the backend: the
/// goal write endpoints answer 503 and the reason goes to the log.
#[derive(Debug, Clone)]
pub enum GoalsSetting {
    Enabled(GoalsConfig),
    Disabled {
        /// Why, without any secret value.
        reason: String,
        /// `true` when something is set but wrong or incomplete (logged as an
        /// error); `false` when nothing is set (logged as info).
        misconfigured: bool,
    },
}

#[derive(Debug, Clone)]
pub struct GoalsConfig {
    pub tw_api_url: String,
    pub tw_api_key: Secret,
    /// Approver, release signer and platform address of every goal escrow.
    pub platform: PlatformKey,
    /// Dispute resolver of every goal escrow. Must differ from `platform`:
    /// the escrow contract does not let its dispute resolver open a dispute.
    pub dispute_resolver: PlatformKey,
    pub network_passphrase: String,
    pub usdc_issuer: String,
}

/// A secret string. Debug never prints it.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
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
            goals: goals_from_env()?,
        })
    }
}

/// Reads the goals variables. Only a non-unicode value is a hard error (like
/// every other variable); anything else missing or wrong disables goals.
fn goals_from_env() -> Result<GoalsSetting, ConfigError> {
    let api_key = string_var("TW_API_KEY", "")?;
    let platform = string_var("PLATFORM_SECRET", "")?;
    let resolver = string_var("DISPUTE_RESOLVER_SECRET", "")?;
    Ok(goals_setting(GoalsVars {
        tw_api_url: string_var("TW_API_URL", DEFAULT_TW_API_URL)?,
        api_key,
        platform,
        resolver,
        network_passphrase: string_var("NETWORK_PASSPHRASE", TESTNET_PASSPHRASE)?,
        usdc_issuer: string_var("USDC_ISSUER", DEFAULT_USDC_ISSUER)?,
    }))
}

struct GoalsVars {
    tw_api_url: String,
    api_key: String,
    platform: String,
    resolver: String,
    network_passphrase: String,
    usdc_issuer: String,
}

fn goals_setting(vars: GoalsVars) -> GoalsSetting {
    let disabled = |reason: &str, misconfigured: bool| GoalsSetting::Disabled {
        reason: reason.to_string(),
        misconfigured,
    };
    let required = [
        ("TW_API_KEY", &vars.api_key),
        ("PLATFORM_SECRET", &vars.platform),
        ("DISPUTE_RESOLVER_SECRET", &vars.resolver),
    ];
    let missing: Vec<&str> = required.iter().filter(|(_, v)| v.is_empty()).map(|(name, _)| *name).collect();
    if missing.len() == required.len() {
        return disabled("TW_API_KEY, PLATFORM_SECRET and DISPUTE_RESOLVER_SECRET are not set", false);
    }
    if !missing.is_empty() {
        return disabled(&format!("{} not set", missing.join(", ")), true);
    }
    // The error never includes the value: these are secrets.
    let Ok(platform) = PlatformKey::from_secret(&vars.platform) else {
        return disabled("PLATFORM_SECRET is not a valid secret seed (S..., 56 characters)", true);
    };
    let Ok(dispute_resolver) = PlatformKey::from_secret(&vars.resolver) else {
        return disabled("DISPUTE_RESOLVER_SECRET is not a valid secret seed (S..., 56 characters)", true);
    };
    if platform.address() == dispute_resolver.address() {
        return disabled(
            "PLATFORM_SECRET and DISPUTE_RESOLVER_SECRET are the same account: the escrow's dispute resolver cannot open a dispute",
            true,
        );
    }
    let url = vars.tw_api_url.trim_end_matches('/').to_string();
    if !url.starts_with("https://") {
        return disabled(&format!("TW_API_URL must start with https:// (got {url:?})"), true);
    }
    if account_public_key(&vars.usdc_issuer).is_none() {
        return disabled(&format!("USDC_ISSUER is not a G... account (got {:?})", vars.usdc_issuer), true);
    }
    GoalsSetting::Enabled(GoalsConfig {
        tw_api_url: url,
        tw_api_key: Secret::new(vars.api_key),
        platform,
        dispute_resolver,
        network_passphrase: vars.network_passphrase,
        usdc_issuer: vars.usdc_issuer,
    })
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

    fn secret(seed: u8) -> String {
        stellar_strkey::Unredacted(stellar_strkey::ed25519::PrivateKey([seed; 32])).to_string()
    }

    fn vars(api_key: &str, platform: &str, resolver: &str) -> GoalsVars {
        GoalsVars {
            tw_api_url: DEFAULT_TW_API_URL.into(),
            api_key: api_key.into(),
            platform: platform.into(),
            resolver: resolver.into(),
            network_passphrase: TESTNET_PASSPHRASE.into(),
            usdc_issuer: DEFAULT_USDC_ISSUER.into(),
        }
    }

    fn disabled(setting: GoalsSetting) -> (String, bool) {
        match setting {
            GoalsSetting::Disabled { reason, misconfigured } => (reason, misconfigured),
            GoalsSetting::Enabled(_) => panic!("expected goals to be disabled"),
        }
    }

    #[test]
    fn goals_are_off_and_quiet_when_nothing_is_set() {
        let (reason, misconfigured) = disabled(goals_setting(vars("", "", "")));
        assert!(!misconfigured);
        assert!(reason.contains("TW_API_KEY"), "{reason}");
    }

    #[test]
    fn goals_need_every_secret() {
        let (reason, misconfigured) = disabled(goals_setting(vars("key", &secret(1), "")));
        assert!(misconfigured);
        assert_eq!(reason, "DISPUTE_RESOLVER_SECRET not set");
    }

    #[test]
    fn invalid_secrets_disable_goals_without_leaking_them() {
        let bad = "SNOTAREALSEEDBUTLOOKSSECRETXXXXXXXXXXXXXXXXXXXXXXXXXXXX";
        let (reason, misconfigured) = disabled(goals_setting(vars("key", bad, &secret(2))));
        assert!(misconfigured);
        assert!(!reason.contains(bad), "{reason}");
        assert!(reason.starts_with("PLATFORM_SECRET"), "{reason}");

        let (reason, _) = disabled(goals_setting(vars("key", &secret(1), &secret(1))));
        assert!(reason.contains("same account"), "{reason}");
    }

    #[test]
    fn goals_config_with_every_value() {
        let mut v = vars("tw-key", &secret(1), &secret(2));
        v.tw_api_url = "https://dev.api.trustlesswork.com/".into();
        let GoalsSetting::Enabled(config) = goals_setting(v) else {
            panic!("expected goals to be enabled");
        };
        assert_eq!(config.tw_api_url, "https://dev.api.trustlesswork.com");
        assert_ne!(config.platform.address(), config.dispute_resolver.address());
        let debug = format!("{config:?}");
        assert!(!debug.contains("tw-key"), "{debug}");
        assert!(!debug.contains(&secret(1)), "{debug}");

        let mut v = vars("tw-key", &secret(1), &secret(2));
        v.tw_api_url = "http://dev.api.trustlesswork.com".into();
        assert!(disabled(goals_setting(v)).1);
        let mut v = vars("tw-key", &secret(1), &secret(2));
        v.usdc_issuer = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA".into();
        assert!(disabled(goals_setting(v)).1);
    }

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
