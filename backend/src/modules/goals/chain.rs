//! What the goals module asks the Stellar RPC: did this transaction land and
//! what did it return, and what does an escrow hold right now. The backend
//! confirms every goal transaction and reads every escrow here instead of
//! trusting the client or Trustless Work's word for it.

use std::future::Future;

use stellar_xdr::{
    ContractDataDurability, Hash, LedgerEntryData, LedgerKey, LedgerKeyContractData, Limits, ReadXdr, ScAddress,
    ScSymbol, ScVal,
};
use thiserror::Error;

use super::escrow::{EscrowOnChain, EscrowState};
use crate::stellar_tx::{i128_value, map_field, return_value};

#[derive(Debug, Clone, PartialEq)]
pub enum TxStatus {
    /// Unknown to the RPC: not submitted yet, still pending, or older than
    /// its retention window.
    NotFound,
    Failed,
    Success {
        /// Return value of the Soroban call, when the meta has one.
        return_value: Option<ScVal>,
    },
}

#[derive(Debug, Error)]
#[error("{0}")]
pub struct ChainError(pub String);

pub trait Chain: Send + Sync {
    fn transaction(&self, hash: [u8; 32]) -> impl Future<Output = Result<TxStatus, ChainError>> + Send;

    /// The escrow stored by contract `escrow` and its balance of `token`
    /// (a Stellar Asset Contract). Fails when the escrow has no data.
    fn escrow(&self, escrow: &str, token: &str) -> impl Future<Output = Result<EscrowOnChain, ChainError>> + Send;
}

/// Ledger key of the escrow's `DataKey::Escrow` entry (a unit enum variant
/// is stored as a one-symbol vector), in persistent storage.
fn escrow_key(escrow: &ScAddress) -> Result<LedgerKey, ChainError> {
    contract_data_key(escrow.clone(), vec![symbol("Escrow")?])
}

/// Ledger key of `holder`'s balance in a Stellar Asset Contract:
/// `DataKey::Balance(Address)` in persistent storage.
fn balance_key(token: &ScAddress, holder: &ScAddress) -> Result<LedgerKey, ChainError> {
    contract_data_key(token.clone(), vec![symbol("Balance")?, ScVal::Address(holder.clone())])
}

fn contract_data_key(contract: ScAddress, key: Vec<ScVal>) -> Result<LedgerKey, ChainError> {
    let key = key.try_into().map_err(|_| ChainError("ledger key too long".into()))?;
    Ok(LedgerKey::ContractData(LedgerKeyContractData {
        contract,
        key: ScVal::Vec(Some(key)),
        durability: ContractDataDurability::Persistent,
    }))
}

fn symbol(name: &str) -> Result<ScVal, ChainError> {
    let name = name.try_into().map_err(|_| ChainError(format!("invalid symbol {name}")))?;
    Ok(ScVal::Symbol(ScSymbol(name)))
}

fn contract(address: &str) -> Result<ScAddress, ChainError> {
    match address.parse::<ScAddress>() {
        Ok(contract @ ScAddress::Contract(_)) => Ok(contract),
        _ => Err(ChainError(format!("{address} is not a contract address"))),
    }
}

/// Amount of a Stellar Asset Contract balance entry (`BalanceValue`:
/// `{ amount, authorized, clawback }`).
fn balance_amount(value: &ScVal) -> Result<i128, ChainError> {
    match value {
        ScVal::Map(Some(map)) => map_field(map, "amount").and_then(i128_value),
        _ => None,
    }
    .ok_or_else(|| ChainError("the escrow's token balance has an unexpected shape".into()))
}

/// The Stellar RPC (`getTransaction`).
pub struct RpcChain {
    client: stellar_rpc_client::Client,
}

impl RpcChain {
    pub fn new(client: stellar_rpc_client::Client) -> Self {
        Self { client }
    }
}

impl Chain for RpcChain {
    async fn transaction(&self, hash: [u8; 32]) -> Result<TxStatus, ChainError> {
        let response = self
            .client
            .get_transaction(&Hash(hash))
            .await
            .map_err(|e| ChainError(e.to_string()))?;
        Ok(match response.status.as_str() {
            "SUCCESS" => TxStatus::Success {
                return_value: response.result_meta.as_ref().and_then(return_value).cloned(),
            },
            "FAILED" => TxStatus::Failed,
            "NOT_FOUND" => TxStatus::NotFound,
            other => return Err(ChainError(format!("unknown transaction status {other:?}"))),
        })
    }

    async fn escrow(&self, escrow: &str, token: &str) -> Result<EscrowOnChain, ChainError> {
        let escrow_address = contract(escrow)?;
        let token_address = contract(token)?;
        let keys = [escrow_key(&escrow_address)?, balance_key(&token_address, &escrow_address)?];
        let response = self
            .client
            .get_ledger_entries(&keys)
            .await
            .map_err(|e| ChainError(e.to_string()))?;
        let mut state = None;
        // No balance entry: the escrow never held the token.
        let mut balance = 0;
        for entry in response.entries.unwrap_or_default() {
            let data = LedgerEntryData::from_xdr_base64(&entry.xdr, Limits::none())
                .map_err(|e| ChainError(format!("unreadable ledger entry: {e}")))?;
            let LedgerEntryData::ContractData(data) = data else {
                return Err(ChainError("the RPC returned a ledger entry that is not contract data".into()));
            };
            if data.contract == escrow_address {
                state = Some(EscrowState::from_scval(&data.val).map_err(|e| ChainError(format!("escrow {escrow}: {e}")))?);
            } else if data.contract == token_address {
                balance = balance_amount(&data.val)?;
            }
        }
        let escrow = state.ok_or_else(|| ChainError(format!("escrow {escrow} has no data on-chain")))?;
        Ok(EscrowOnChain { escrow, balance })
    }
}

#[cfg(test)]
pub mod mock {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    /// A chain where every transaction is `NotFound` the first time it is
    /// asked about (before the backend sends it) and `Success` afterwards,
    /// unless `script` says otherwise for that hash. Escrows are whatever the
    /// test stored in `escrows` (the mock does not apply transactions).
    #[derive(Default)]
    pub struct MockChain {
        /// Per-hash answers, served in order; the last one repeats.
        pub script: Mutex<HashMap<[u8; 32], Vec<TxStatus>>>,
        pub seen: Mutex<Vec<[u8; 32]>>,
        /// Return value of auto-landed transactions.
        pub return_value: Mutex<Option<ScVal>>,
        /// Escrow state by escrow address.
        pub escrows: Mutex<HashMap<String, EscrowOnChain>>,
        /// Token asked for on each escrow read.
        pub tokens: Mutex<Vec<String>>,
    }

    impl MockChain {
        pub fn script(&self, hash: [u8; 32], statuses: Vec<TxStatus>) {
            self.script.lock().expect("lock").insert(hash, statuses);
        }

        pub fn set_escrow(&self, escrow: &str, state: EscrowOnChain) {
            self.escrows.lock().expect("lock").insert(escrow.to_string(), state);
        }

        /// Changes the stored escrow of `escrow` in place.
        pub fn update_escrow(&self, escrow: &str, change: impl FnOnce(&mut EscrowOnChain)) {
            let mut escrows = self.escrows.lock().expect("lock");
            change(escrows.get_mut(escrow).expect("escrow set by the test"));
        }
    }

    impl Chain for MockChain {
        async fn transaction(&self, hash: [u8; 32]) -> Result<TxStatus, ChainError> {
            let first_time = {
                let mut seen = self.seen.lock().expect("lock");
                let first = !seen.contains(&hash);
                seen.push(hash);
                first
            };
            if let Some(statuses) = self.script.lock().expect("lock").get_mut(&hash) {
                return Ok(if statuses.len() > 1 { statuses.remove(0) } else { statuses[0].clone() });
            }
            Ok(if first_time {
                TxStatus::NotFound
            } else {
                TxStatus::Success {
                    return_value: self.return_value.lock().expect("lock").clone(),
                }
            })
        }

        async fn escrow(&self, escrow: &str, token: &str) -> Result<EscrowOnChain, ChainError> {
            self.tokens.lock().expect("lock").push(token.to_string());
            self.escrows
                .lock()
                .expect("lock")
                .get(escrow)
                .cloned()
                .ok_or_else(|| ChainError(format!("escrow {escrow} has no data on-chain")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stellar_tx::test_support::{i128_arg, struct_val};

    #[test]
    fn ledger_keys_match_the_contracts_storage() {
        let escrow = contract("CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG").expect("escrow");
        let token = contract("CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA").expect("token");
        let LedgerKey::ContractData(key) = escrow_key(&escrow).expect("key") else { panic!("contract data") };
        assert_eq!(key.contract, escrow);
        assert_eq!(key.durability, ContractDataDurability::Persistent);
        assert_eq!(key.key, ScVal::Vec(Some(vec![symbol("Escrow").expect("symbol")].try_into().expect("vec"))));
        let LedgerKey::ContractData(key) = balance_key(&token, &escrow).expect("key") else { panic!("contract data") };
        assert_eq!(key.contract, token);
        let ScVal::Vec(Some(parts)) = &key.key else { panic!("vec") };
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1], ScVal::Address(escrow));

        assert!(contract("GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5").is_err(), "accounts are not escrows");
        let value = struct_val(vec![
            ("amount", i128_arg(42)),
            ("authorized", ScVal::Bool(true)),
            ("clawback", ScVal::Bool(false)),
        ]);
        assert_eq!(balance_amount(&value).expect("amount"), 42);
        assert!(balance_amount(&ScVal::Void).is_err());
    }

    /// Reads a real escrow-less contract on testnet: the USDC contract has no
    /// `Escrow` entry, so this must fail cleanly (not panic, not succeed).
    /// Needs network: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "needs network access to soroban-testnet.stellar.org"]
    async fn a_contract_without_an_escrow_is_an_error_on_testnet() {
        let client = stellar_rpc_client::Client::new("https://soroban-testnet.stellar.org").expect("client");
        let usdc = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
        let err = RpcChain::new(client).escrow(usdc, usdc).await.expect_err("no escrow");
        assert!(err.0.contains("no data"), "{err}");
    }

    /// A hash nobody sent is `NotFound` on the real testnet RPC (not an
    /// error). Needs network: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "needs network access to soroban-testnet.stellar.org"]
    async fn unknown_transaction_is_not_found_on_testnet() {
        let client = stellar_rpc_client::Client::new("https://soroban-testnet.stellar.org").expect("client");
        let status = RpcChain::new(client).transaction([7; 32]).await.expect("rpc");
        assert_eq!(status, TxStatus::NotFound);
    }
}
