//! What the rewards module asks the Stellar RPC: send a transaction the
//! issuer signed, see whether it landed, and read the issuer's XLM balance.
//! ACTA builds the transactions but never sends them for us, so they go
//! through our own RPC.

use std::future::Future;

use stellar_xdr::TransactionEnvelope;

pub use crate::soroban_rpc::{ChainError, SendError, TxStatus};
use crate::soroban_rpc::{contract_exists, native_balance, submit_transaction, transaction_status};

pub trait RewardsChain: Send + Sync {
    fn transaction(&self, hash: [u8; 32]) -> impl Future<Output = Result<TxStatus, ChainError>> + Send;

    /// Ok means the RPC took it, not that it landed: poll
    /// [`RewardsChain::transaction`].
    fn send(&self, envelope: &TransactionEnvelope) -> impl Future<Output = Result<(), SendError>> + Send;

    /// XLM balance of `account` (`G...`) in stroops.
    fn xlm_balance(&self, account: &str) -> impl Future<Output = Result<i64, ChainError>> + Send;

    /// Whether the supporter's ACTA vault contract (`C...`) is already deployed.
    fn vault_exists(&self, vault: &str) -> impl Future<Output = Result<bool, ChainError>> + Send;
}

/// The real RPC.
pub struct RpcRewardsChain {
    client: stellar_rpc_client::Client,
}

impl RpcRewardsChain {
    pub fn new(client: stellar_rpc_client::Client) -> Self {
        Self { client }
    }
}

impl RewardsChain for RpcRewardsChain {
    async fn transaction(&self, hash: [u8; 32]) -> Result<TxStatus, ChainError> {
        transaction_status(&self.client, hash).await
    }

    async fn send(&self, envelope: &TransactionEnvelope) -> Result<(), SendError> {
        submit_transaction(&self.client, envelope).await
    }

    async fn xlm_balance(&self, account: &str) -> Result<i64, ChainError> {
        native_balance(&self.client, account).await
    }

    async fn vault_exists(&self, vault: &str) -> Result<bool, ChainError> {
        contract_exists(&self.client, vault).await
    }
}

#[cfg(test)]
pub mod mock {
    //! An RPC where every sent transaction lands on the next read, unless a
    //! test sets another [`Outcome`].

    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    use tokio::sync::{Notify, Semaphore};

    use super::*;
    use crate::stellar_tx::{network_id, tx_hash, TESTNET_PASSPHRASE};

    /// What happens to a transaction once it is sent.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum Outcome {
        #[default]
        Lands,
        /// Never shows up on the RPC.
        Unseen,
        Fails,
    }

    pub struct MockRewardsChain {
        pub outcome: Mutex<Outcome>,
        /// Transactions that never show up, whatever `outcome` says (one
        /// that expired unseen).
        pub never_lands: Mutex<Vec<[u8; 32]>>,
        /// Hashes of the transactions sent, in order.
        pub sent: Mutex<Vec<[u8; 32]>>,
        /// Every transaction sent, as sent (signed).
        pub envelopes: Mutex<Vec<TransactionEnvelope>>,
        /// When set, `send` fails with this error (the envelope is not taken).
        pub refuse_send: Mutex<Option<SendError>>,
        /// The issuer's XLM balance in stroops, or the error reading it.
        pub balance: Mutex<Result<i64, String>>,
        /// Vault contracts (`C...`) reported as already deployed on-chain.
        pub existing_vaults: Mutex<HashSet<String>>,
        /// When set, `vault_exists` fails with this error.
        pub vault_exists_error: Mutex<Option<String>>,
        /// When set, every status read of a sent transaction signals
        /// `status_waiting`, then waits for a permit here: a test holds a
        /// claim while it confirms its issue.
        pub status_gate: Mutex<Option<Arc<Semaphore>>>,
        pub status_waiting: Notify,
    }

    impl Default for MockRewardsChain {
        fn default() -> Self {
            Self {
                outcome: Mutex::default(),
                never_lands: Mutex::default(),
                sent: Mutex::default(),
                envelopes: Mutex::default(),
                refuse_send: Mutex::default(),
                // 10 000 XLM: well above the floor.
                balance: Mutex::new(Ok(100_000_000_000)),
                existing_vaults: Mutex::default(),
                vault_exists_error: Mutex::default(),
                status_gate: Mutex::default(),
                status_waiting: Notify::new(),
            }
        }
    }

    impl MockRewardsChain {
        pub fn sent_count(&self) -> usize {
            self.sent.lock().expect("lock").len()
        }
    }

    impl RewardsChain for MockRewardsChain {
        async fn transaction(&self, hash: [u8; 32]) -> Result<TxStatus, ChainError> {
            if !self.sent.lock().expect("lock").contains(&hash) || self.never_lands.lock().expect("lock").contains(&hash) {
                return Ok(TxStatus::NotFound);
            }
            let gate = self.status_gate.lock().expect("lock").clone();
            if let Some(gate) = gate {
                self.status_waiting.notify_one();
                gate.acquire().await.expect("gate open").forget();
            }
            Ok(match *self.outcome.lock().expect("lock") {
                Outcome::Lands => TxStatus::Success { return_value: None },
                Outcome::Unseen => TxStatus::NotFound,
                Outcome::Fails => TxStatus::Failed,
            })
        }

        async fn send(&self, envelope: &TransactionEnvelope) -> Result<(), SendError> {
            match &*self.refuse_send.lock().expect("lock") {
                Some(SendError::Rejected(m)) => return Err(SendError::Rejected(m.clone())),
                Some(SendError::NotTaken(m)) => return Err(SendError::NotTaken(m.clone())),
                Some(SendError::Unknown(m)) => return Err(SendError::Unknown(m.clone())),
                None => {}
            }
            let hash = tx_hash(envelope, network_id(TESTNET_PASSPHRASE)).map_err(|e| SendError::Unknown(e.to_string()))?;
            self.sent.lock().expect("lock").push(hash);
            self.envelopes.lock().expect("lock").push(envelope.clone());
            Ok(())
        }

        async fn xlm_balance(&self, _account: &str) -> Result<i64, ChainError> {
            self.balance.lock().expect("lock").clone().map_err(ChainError)
        }

        async fn vault_exists(&self, vault: &str) -> Result<bool, ChainError> {
            if let Some(err) = self.vault_exists_error.lock().expect("lock").clone() {
                return Err(ChainError(err));
            }
            Ok(self.existing_vaults.lock().expect("lock").contains(vault))
        }
    }
}
