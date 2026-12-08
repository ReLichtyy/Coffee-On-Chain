//! CoffeeOnChain backend: indexes the contract's events into SQLite and serves
//! a read API for the frontend, plus the off-chain creator profile, written
//! only with the owner's signed message. It never signs or sends transactions.

mod app;
mod config;
mod db;
mod error;
mod indexer;
mod modules;
mod stellar;

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;

use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::EnvFilter;

use crate::app::{router, AppState};
use crate::config::{Config, ConfigError};
use crate::db::DbError;
use crate::indexer::store::{self, ContractCheckError};
use crate::indexer::Indexer;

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
    let indexer_task = tokio::spawn(indexer.run(shutdown_rx));

    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, config.port));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|source| StartupError::Bind { addr, source })?;
    tracing::info!(%addr, rpc = %config.rpc_url, contract = %config.contract_id, "api listening");

    let app = router(AppState::new(pool.clone()), config.allowed_origins.clone());
    let served = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(shutdown_tx))
        .await
        .map_err(StartupError::Serve);

    // The signal already told the indexer to stop; wait for it to finish its
    // current page before closing the pool.
    if let Err(err) = indexer_task.await {
        tracing::error!(error = %err, "indexer task panicked or was cancelled");
    }
    pool.close().await;
    tracing::info!("backend stopped");
    served
}

/// Resolves on Ctrl+C (or SIGTERM on Unix) and tells the indexer to stop.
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
