//! What the modules that sign transactions ask the Stellar RPC: did a
//! transaction land and what did it return, send a signed transaction, and
//! read contract storage. Shared by goals (Trustless Work escrows) and rewards
//! (ACTA credentials), which wrap these calls behind their own traits so
//! tests can replace the network.

use jsonrpsee_core::client::ClientT;
use jsonrpsee_core::params::ObjectParams;
use stellar_rpc_client::SendTransactionResponse;
use stellar_xdr::{
    ContractDataDurability, Hash, LedgerEntryData, LedgerKey, LedgerKeyContractData, Limits, ReadXdr, ScAddress,
    ScSymbol, ScVal, TransactionEnvelope, TransactionResult, WriteXdr,
};
use thiserror::Error;

use crate::stellar_tx::return_value;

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

/// `getTransaction`: where `hash` stands.
pub async fn transaction_status(client: &stellar_rpc_client::Client, hash: [u8; 32]) -> Result<TxStatus, ChainError> {
    let response = client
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

/// Why `sendTransaction` did not take a transaction.
#[derive(Debug, Error)]
pub enum SendError {
    /// The RPC answered `ERROR`: the network refused this exact envelope
    /// (`txBadSeq`, `txTooLate`, `txInsufficientBalance`...). Sending it
    /// again cannot make it land.
    #[error("refused by the network: {0}")]
    Rejected(String),
    /// The RPC answered `TRY_AGAIN_LATER`: the node is busy and did not put
    /// the envelope in its queue. It is not in flight, and the same envelope
    /// may be sent again while it is valid.
    #[error("not taken by the RPC: {0}")]
    NotTaken(String),
    /// No answer, or one that says nothing about the envelope (the RPC could
    /// not be reached, a bad response). The same envelope may still land.
    #[error("{0}")]
    Unknown(String),
}

/// `sendTransaction`. Ok means the RPC queued it (`PENDING`) or already had
/// it (`DUPLICATE`), not that it landed: poll [`transaction_status`].
///
/// Read through the client's own HTTP connection instead of
/// `Client::send_transaction`: `stellar-rpc-client` 30.0.0 returns Ok for
/// every status but `ERROR`, so `TRY_AGAIN_LATER` (nothing queued) would look
/// like a transaction in flight.
pub async fn submit_transaction(client: &stellar_rpc_client::Client, envelope: &TransactionEnvelope) -> Result<(), SendError> {
    let xdr = envelope
        .to_xdr_base64(Limits::none())
        .map_err(|e| SendError::Unknown(format!("could not encode the transaction: {e}")))?;
    let mut params = ObjectParams::new();
    params
        .insert("transaction", xdr)
        .map_err(|e| SendError::Unknown(format!("could not build the request: {e}")))?;
    let response: SendTransactionResponse = client
        .client()
        .request("sendTransaction", params)
        .await
        .map_err(|e| SendError::Unknown(format!("no status from sendTransaction: {e}")))?;
    send_outcome(&response)
}

/// What a `sendTransaction` answer says about the envelope.
fn send_outcome(response: &SendTransactionResponse) -> Result<(), SendError> {
    match response.status.as_str() {
        "PENDING" | "DUPLICATE" => Ok(()),
        "TRY_AGAIN_LATER" => Err(SendError::NotTaken(format!("TRY_AGAIN_LATER for {}", response.hash))),
        // The status alone settles it; the result only says why.
        "ERROR" => Err(SendError::Rejected(match &response.error_result_xdr {
            Some(xdr) => match TransactionResult::from_xdr_base64(xdr, Limits::none()) {
                Ok(result) => format!("{:?}", result.result),
                Err(e) => format!("unreadable errorResultXdr ({e}): {xdr}"),
            },
            None => "ERROR without errorResultXdr".into(),
        })),
        other => Err(SendError::Unknown(format!("unknown sendTransaction status {other:?}"))),
    }
}

/// Native balance (XLM, in stroops) of the account `address` (`G...`).
pub async fn native_balance(client: &stellar_rpc_client::Client, address: &str) -> Result<i64, ChainError> {
    client
        .get_account(address)
        .await
        .map(|account| account.balance)
        .map_err(|e| ChainError(e.to_string()))
}

/// Whether `contract` (`C...`) has a live contract instance on-chain.
pub async fn contract_exists(client: &stellar_rpc_client::Client, contract: &str) -> Result<bool, ChainError> {
    let address: ScAddress = contract
        .parse()
        .map_err(|_| ChainError(format!("invalid contract address {contract:?}")))?;
    if !matches!(address, ScAddress::Contract(_)) {
        return Err(ChainError(format!("expected a contract address, got {contract:?}")));
    }
    let key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: address,
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    });
    Ok(!contract_data(client, &[key]).await?.is_empty())
}

/// `getLedgerEntries` for contract data: the values found, keyed by the
/// contract that holds each one. Missing entries are simply absent.
pub async fn contract_data(
    client: &stellar_rpc_client::Client,
    keys: &[LedgerKey],
) -> Result<Vec<(ScAddress, ScVal, ScVal)>, ChainError> {
    let response = client
        .get_ledger_entries(keys)
        .await
        .map_err(|e| ChainError(e.to_string()))?;
    let mut found = Vec::new();
    for entry in response.entries.unwrap_or_default() {
        let data = LedgerEntryData::from_xdr_base64(&entry.xdr, Limits::none())
            .map_err(|e| ChainError(format!("unreadable ledger entry: {e}")))?;
        let LedgerEntryData::ContractData(data) = data else {
            return Err(ChainError("the RPC returned a ledger entry that is not contract data".into()));
        };
        found.push((data.contract, data.key, data.val));
    }
    Ok(found)
}

/// Ledger key of the persistent entry `key` of `contract`. A
/// `#[contracttype]` enum key is stored as a vector: the variant's name as a
/// symbol, then its fields.
pub fn contract_data_key(contract: ScAddress, key: Vec<ScVal>) -> Result<LedgerKey, ChainError> {
    let key = key.try_into().map_err(|_| ChainError("ledger key too long".into()))?;
    Ok(LedgerKey::ContractData(LedgerKeyContractData {
        contract,
        key: ScVal::Vec(Some(key)),
        durability: ContractDataDurability::Persistent,
    }))
}

pub fn symbol(name: &str) -> Result<ScVal, ChainError> {
    let name = name.try_into().map_err(|_| ChainError(format!("invalid symbol {name}")))?;
    Ok(ScVal::Symbol(ScSymbol(name)))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use serde_json::{json, Value};
    use stellar_xdr::{TransactionResultExt, TransactionResultResult};

    use super::*;
    use crate::stellar_tx::test_support::call_envelope;
    use crate::stellar_tx::PlatformKey;

    const CONTRACT: &str = "CDRFQRIP4FA3WMPWCSAM3XEY6EM6EGKRYZRSCSVZ5NHCF6AGEVR2XEPQ";

    /// An RPC on localhost that answers one `sendTransaction` with `result`
    /// (echoing the request's id), then closes.
    fn rpc_answering(result: Value) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("header");
                let line = line.trim_end();
                if line.is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse().expect("length");
                    }
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).expect("body");
            let request: Value = serde_json::from_slice(&body).expect("json-rpc request");
            assert_eq!(request["method"], "sendTransaction");
            let answer = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }).to_string();
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .expect("answer");
        });
        url
    }

    fn answer(status: &str, error_result_xdr: Option<String>) -> Value {
        let mut answer = json!({
            "hash": "ab".repeat(32),
            "status": status,
            "latestLedger": 100,
            "latestLedgerCloseTime": "1765000000",
        });
        if let Some(xdr) = error_result_xdr {
            answer["errorResultXdr"] = json!(xdr);
        }
        answer
    }

    async fn submit(url: &str) -> Result<(), SendError> {
        let client = stellar_rpc_client::Client::new(url).expect("client");
        let issuer = PlatformKey::from_seed(&[2; 32]).expect("key");
        submit_transaction(&client, &call_envelope(&issuer, CONTRACT, "noop", Vec::new(), 1)).await
    }

    /// `TRY_AGAIN_LATER` used to come back Ok (as if the transaction were in
    /// flight); it means nothing was queued.
    #[tokio::test]
    async fn try_again_later_is_not_taken() {
        let outcome = submit(&rpc_answering(answer("TRY_AGAIN_LATER", None))).await;
        assert!(matches!(outcome, Err(SendError::NotTaken(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn pending_and_duplicate_are_taken() {
        for status in ["PENDING", "DUPLICATE"] {
            let outcome = submit(&rpc_answering(answer(status, None))).await;
            assert!(outcome.is_ok(), "{status}: {outcome:?}");
        }
    }

    #[tokio::test]
    async fn an_error_status_is_a_rejection() {
        let result = TransactionResult {
            fee_charged: 100,
            result: TransactionResultResult::TxBadSeq,
            ext: TransactionResultExt::V0,
        };
        let xdr = result.to_xdr_base64(Limits::none()).expect("xdr");
        let outcome = submit(&rpc_answering(answer("ERROR", Some(xdr)))).await;
        assert!(matches!(&outcome, Err(SendError::Rejected(text)) if text == "TxBadSeq"), "{outcome:?}");
        let outcome = submit(&rpc_answering(answer("ERROR", None))).await;
        assert!(matches!(outcome, Err(SendError::Rejected(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn no_answer_or_an_odd_status_is_unknown() {
        let closed = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", closed.local_addr().expect("addr"));
        drop(closed);
        let outcome = submit(&url).await;
        assert!(matches!(outcome, Err(SendError::Unknown(_))), "{outcome:?}");
        let outcome = submit(&rpc_answering(answer("SOMETHING_NEW", None))).await;
        assert!(matches!(outcome, Err(SendError::Unknown(_))), "{outcome:?}");
    }

    #[tokio::test]
    async fn contract_exists_rejects_non_contract_addresses() {
        let client = stellar_rpc_client::Client::new("http://127.0.0.1:1").expect("client");
        assert!(contract_exists(&client, "not-an-address").await.is_err());
        let account = PlatformKey::from_seed(&[2; 32]).expect("key");
        assert!(contract_exists(&client, account.address()).await.is_err());
    }
}
