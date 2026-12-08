//! CoffeeOnChain backend: indexes the contract's events into SQLite and serves
//! a read API for the frontend, plus the off-chain creator profile, written
//! only with the owner's signed message. It never signs for a user. For
//! Trustless Work goals it prepares transactions for wallets to sign and signs
//! only as the platform (docs/decisiones/0011). For supporter credentials it
//! signs only as the ACTA issuer (docs/decisiones/0012).

mod app;
mod clock;
mod config;
mod db;
mod error;
mod http_json;
mod indexer;
mod keccak;
mod modules;
mod rate_limit;
mod soroban_rpc;
mod stellar;
mod stellar_tx;

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;

use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::EnvFilter;

use crate::app::{router, AppState, GoalsRuntime, RewardsRuntime};
use crate::config::{Config, ConfigError, GoalsSetting, RewardsSetting};
use crate::db::DbError;
use crate::indexer::store::{self, ContractCheckError};
use crate::indexer::Indexer;
use crate::modules::goals::chain::RpcChain;
use crate::modules::goals::service::Runtime;
use crate::modules::goals::trustless::HttpTwApi;
use crate::modules::goals::worker;
use crate::modules::rewards::acta::HttpActaApi;
use crate::modules::rewards::chain::RpcRewardsChain;
use crate::modules::rewards::service::Runtime as RewardsRuntimeOf;

#[derive(Debug, Error)]
enum StartupError {
    #[error("configuration: {0}")]
    Config(#[from] ConfigError),
    #[error("database: {0}")]
    Db(#[from] DbError),
    #[error("database {url}: {source}")]
    Contract {
        url: String,
        #[source]
        source: ContractCheckError,
    },
    // Boxed: `stellar_rpc_client::Error` is large (>= 256 bytes).
    #[error("rpc client: {0}")]
    Rpc(Box<stellar_rpc_client::Error>),
    #[error("could not bind {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("server error: {0}")]
    Serve(#[source] std::io::Error),
}

impl From<stellar_rpc_client::Error> for StartupError {
    fn from(err: stellar_rpc_client::Error) -> Self {
        Self::Rpc(Box::new(err))
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    load_dotenv();
    init_tracing();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "backend failed to start or crashed");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), StartupError> {
    let config = Config::from_env()?;
    let pool = db::connect(&config.database_url).await?;
    store::bind_contract(&pool, &config.contract_id)
        .await
        .map_err(|source| StartupError::Contract {
            url: config.database_url.clone(),
            source,
        })?;
    let client = stellar_rpc_client::Client::new(&config.rpc_url)?;

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let indexer = Indexer::new(
        client,
        pool.clone(),
        config.contract_id.clone(),
        config.start_ledger,
        config.poll_interval,
    );
    let indexer_task = tokio::spawn(indexer.run(shutdown_rx.clone()));

    let state = AppState::with_runtimes(pool.clone(), goals_runtime(&config)?, rewards_runtime(&config)?);
    let goals_task = state
        .goals
        .enabled()
        .then(|| tokio::spawn(worker::run(state.goals.clone(), worker::TICK_INTERVAL, shutdown_rx)));

    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, config.port));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|source| StartupError::Bind { addr, source })?;
    tracing::info!(%addr, rpc = %config.rpc_url, contract = %config.contract_id, "api listening");

    let app = router(state, config.allowed_origins.clone());
    // Connect info gives the rate limit the client's address when the
    // request did not come through Fly's proxy (local runs).
    let served = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal(shutdown_tx))
        .await
        .map_err(StartupError::Serve);

    // The signal already told the indexer to stop; wait for it to finish its
    // current page before closing the pool.
    if let Err(err) = indexer_task.await {
        tracing::error!(error = %err, "indexer task panicked or was cancelled");
    }
    if let Some(task) = goals_task {
        if let Err(err) = task.await {
            tracing::error!(error = %err, "goals worker panicked or was cancelled");
        }
    }
    pool.close().await;
    tracing::info!("backend stopped");
    served
}

/// Trustless Work client, RPC and platform keys for goals, or `None` (logged)
/// when goals are off. Never logs a secret: only the platform addresses.
fn goals_runtime(config: &Config) -> Result<Option<GoalsRuntime>, StartupError> {
    let goals = match &config.goals {
        GoalsSetting::Enabled(goals) => goals,
        GoalsSetting::Disabled { reason, misconfigured } => {
            if *misconfigured {
                tracing::error!(%reason, "goals are OFF: fix the goals variables to enable them");
            } else {
                tracing::info!(%reason, "goals are off");
            }
            return Ok(None);
        }
    };
    let tw = match HttpTwApi::new(&goals.tw_api_url, &goals.tw_api_key) {
        Ok(tw) => tw,
        Err(err) => {
            tracing::error!(error = %err, "goals are OFF: could not build the Trustless Work client");
            return Ok(None);
        }
    };
    let chain = RpcChain::new(stellar_rpc_client::Client::new(&config.rpc_url)?);
    let runtime = match Runtime::new(
        tw,
        chain,
        goals.platform.clone(),
        goals.dispute_resolver.clone(),
        goals.network_passphrase.clone(),
        goals.usdc_issuer.clone(),
    ) {
        Ok(runtime) => runtime,
        Err(err) => {
            tracing::error!(error = %err, "goals are OFF");
            return Ok(None);
        }
    };
    tracing::info!(
        tw = %goals.tw_api_url,
        platform = %goals.platform.address(),
        dispute_resolver = %goals.dispute_resolver.address(),
        usdc = %runtime.usdc_token,
        "goals are on"
    );
    Ok(Some(runtime))
}

/// ACTA client, RPC and issuer key for supporter credentials, or `None`
/// (logged) when they are off. Never logs a secret: only the issuer address.
fn rewards_runtime(config: &Config) -> Result<Option<RewardsRuntime>, StartupError> {
    let rewards = match &config.rewards {
        RewardsSetting::Enabled(rewards) => rewards,
        RewardsSetting::Disabled { reason, misconfigured } => {
            if *misconfigured {
                tracing::error!(%reason, "supporter credentials are OFF: fix the ACTA variables to enable them");
            } else {
                tracing::info!(%reason, "supporter credentials are off");
            }
            return Ok(None);
        }
    };
    let acta = match HttpActaApi::new(&rewards.acta_api_url, &rewards.acta_api_key) {
        Ok(acta) => acta,
        Err(err) => {
            tracing::error!(error = %err, "supporter credentials are OFF: could not build the ACTA client");
            return Ok(None);
        }
    };
    let chain = RpcRewardsChain::new(stellar_rpc_client::Client::new(&config.rpc_url)?);
    let runtime = match RewardsRuntimeOf::new(
        acta,
        chain,
        rewards.issuer.clone(),
        rewards.issuer_did.clone(),
        rewards.factory.clone(),
        &config.network_passphrase,
    ) {
        Ok(runtime) => runtime,
        Err(err) => {
            tracing::error!(error = %err, "supporter credentials are OFF");
            return Ok(None);
        }
    };
    tracing::info!(
        acta = %rewards.acta_api_url,
        issuer = %rewards.issuer.address(),
        issuer_did = %rewards.issuer_did,
        factory = %rewards.factory,
        "supporter credentials are on"
    );
    Ok(Some(runtime))
}

/// Resolves on Ctrl+C (or SIGTERM on Unix) and tells the indexer and the
/// goals worker to stop.
async fn shutdown_signal(shutdown_tx: watch::Sender<bool>) {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "could not listen for Ctrl+C");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "could not listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
    tracing::info!("shutdown signal received");
    if shutdown_tx.send(true).is_err() {
        tracing::warn!("indexer already stopped");
    }
}

/// Loads `.env` from the working directory (run from `backend/`) if present.
/// Real environment variables win over the file. A missing file is normal
/// (defaults apply); a broken one is reported.
fn load_dotenv() {
    if let Err(err) = dotenvy::from_path(".env") {
        if !err.not_found() {
            // Tracing is not initialized yet.
            eprintln!("warning: could not load .env: {err}");
        }
    }
}

fn init_tracing() {
    let filter = match EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env()
    {
        Ok(filter) => filter,
        Err(err) => {
            eprintln!("warning: invalid RUST_LOG ({err}), using info");
            EnvFilter::new("info")
        }
    };
    tracing_subscriber::fmt().with_env_filter(filter).init();
}
