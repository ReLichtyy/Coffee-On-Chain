//! Supporter credentials: what is stored, what the API takes and returns,
//! and the values the credential is built from (docs/decisiones/0012).

use serde::{Deserialize, Serialize};
use stellar_xdr::{Limits, ScAddress, ScVal, WriteXdr};

use crate::keccak::keccak256;
use crate::stellar_tx::{deployed_contract_id, TESTNET_PASSPHRASE};

/// Prefix of every credential id: `sup-<creator's G...>`. One credential per
/// creator in each supporter's vault (the vault refuses a repeated id).
const VC_ID_PREFIX: &str = "sup-";

/// The `type` that marks the credential as ours, after `VerifiableCredential`.
const CREDENTIAL_TYPE: &str = "CoffeeOnChainSupporter";

/// First line of the message a supporter signs to read the exclusive content.
const ACCESS_TITLE: &str = "CoffeeOnChain exclusive access";

/// Passphrase of Stellar's public network.
const MAINNET_PASSPHRASE: &str = "Public Global Stellar Network ; September 2015";

/// Network segment of the DIDs (`did:pkh:stellar:<network>:G...`). ACTA
/// uses `testnet` and `mainnet`; `None` for any other network, where
/// supporter credentials stay off.
pub fn did_network(passphrase: &str) -> Option<&'static str> {
    match passphrase {
        TESTNET_PASSPHRASE => Some("testnet"),
        MAINNET_PASSPHRASE => Some("mainnet"),
        _ => None,
    }
}

/// `did:pkh:stellar:<network>:<address>`: the DID of a wallet, used as the
/// credential's subject and as the vault's `didUri`.
pub fn wallet_did(network: &str, address: &str) -> String {
    format!("did:pkh:stellar:{network}:{address}")
}

/// Id of the credential `creator` gives its supporters (60 bytes; the vault
/// takes up to 64).
pub fn vc_id(creator: &str) -> String {
    format!("{VC_ID_PREFIX}{creator}")
}

/// The credential's payload (`vcData`): a W3C VC 2.0 JSON with no personal
/// data, only wallets, the handle and the threshold at issuance. ACTA
/// encrypts it before it goes on-chain.
pub fn vc_data(network: &str, supporter: &str, creator: &str, handle: &str, min_tips: u32) -> String {
    serde_json::json!({
        "@context": ["https://www.w3.org/ns/credentials/v2"],
        "type": ["VerifiableCredential", CREDENTIAL_TYPE],
        "credentialSubject": {
            "id": wallet_did(network, supporter),
            "creator": creator,
            "handle": handle,
            "minTips": min_tips,
        },
    })
    .to_string()
}

/// Address of `owner`'s canonical ACTA vault (user salt of 32 zero bytes,
/// what the ACTA API uses by default): the factory deploys it with salt
/// `keccak256(user_salt || XDR(owner))`, where `XDR(owner)` is the address
/// as an `ScVal` (Soroban's `Address::to_xdr`). `None` for an invalid
/// address. See `vc-vault-factory/src/contract.rs` (`derive_salt`).
pub fn vault_address(factory: &str, owner: &str, network_id: [u8; 32]) -> Option<String> {
    let factory: ScAddress = factory.parse().ok()?;
    let owner: ScAddress = owner.parse().ok()?;
    let mut preimage = vec![0u8; 32];
    preimage.extend(ScVal::Address(owner).to_xdr(Limits::none()).ok()?);
    deployed_contract_id(&factory, keccak256(&preimage), network_id)
}

/// The exact text a supporter signs to read `handle`'s exclusive content
/// (SEP-53 or Cavos). Lines joined with `\n`, no trailing newline.
pub fn access_message(handle: &str, wallet: &str, ts: i64) -> String {
    format!("{ACCESS_TITLE}\nhandle:{handle}\nwallet:{wallet}\nts:{ts}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialStatus {
    Pending,
    Issued,
    Failed,
    Revoked,
}

impl CredentialStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Issued => "issued",
            Self::Failed => "failed",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => Self::Pending,
            "issued" => Self::Issued,
            "failed" => Self::Failed,
            "revoked" => Self::Revoked,
            _ => return None,
        })
    }
}

impl Serialize for CredentialStatus {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// The signed issue transaction of the current attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTx {
    /// Hex.
    pub hash: String,
    pub signed_xdr: String,
    /// Its `maxTime` (unix seconds): after it, it can no longer land.
    pub expires_at: i64,
}

/// A row of `supporter_credentials`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub creator: String,
    pub supporter: String,
    pub vc_id: String,
    pub vault: String,
    pub status: CredentialStatus,
    pub tx: Option<StoredTx>,
    pub issued_at: Option<i64>,
    pub checked_at: Option<i64>,
    /// Unix seconds of the last change an attempt made to the row.
    pub updated_at: i64,
}

/// `credential` in the supporter JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialView {
    pub status: CredentialStatus,
    pub vc_id: String,
    pub vault: String,
    /// Hash of the issue transaction, `null` before one is signed.
    pub tx_hash: Option<String>,
    /// Unix seconds, `null` until issued.
    pub issued_at: Option<i64>,
}

impl From<&Credential> for CredentialView {
    fn from(c: &Credential) -> Self {
        Self {
            status: c.status,
            vc_id: c.vc_id.clone(),
            vault: c.vault.clone(),
            tx_hash: c.tx.as_ref().map(|tx| tx.hash.clone()),
            issued_at: c.issued_at,
        }
    }
}

/// `GET` and `POST /api/creators/{handle}/supporter`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupporterView {
    /// Tips the creator asks for now.
    pub threshold: u32,
    /// Tips the wallet gave the creator, as indexed.
    pub tips: u32,
    pub eligible: bool,
    pub credential: Option<CredentialView>,
}

/// Body of `POST /api/creators/{handle}/supporter`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimRequest {
    pub wallet: String,
}

/// How the access message was signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageScheme {
    /// SEP-53 (`signMessage` of Freighter and other SEP-43 wallets).
    Sep53,
    /// `signMessage` of a Cavos account.
    Cavos,
}

/// Body of `POST /api/creators/{handle}/exclusive`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExclusiveRequest {
    pub wallet: String,
    /// Unix seconds when the wallet signed.
    pub ts: i64,
    pub scheme: MessageScheme,
    /// Signature of [`access_message`], base64 (or hex).
    pub signature: String,
}

/// The exclusive content, `null` where the creator left it empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExclusiveView {
    pub text: Option<String>,
    pub url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stellar_tx::network_id;

    /// ACTA's vault factory on testnet (`GET https://sandbox-api.acta.build/config`).
    const FACTORY: &str = "CDRFQRIP4FA3WMPWCSAM3XEY6EM6EGKRYZRSCSVZ5NHCF6AGEVR2XEPQ";

    #[test]
    fn vault_address_matches_the_factory_on_testnet() {
        // The address `deploy_sponsored(_, owner, _, 32 zero bytes)` returns,
        // read with simulateTransaction on the testnet RPC on 2026-12-08.
        let testnet = network_id(TESTNET_PASSPHRASE);
        assert_eq!(
            vault_address(FACTORY, "GBXFXNDLV4LSWA4VB7YIL5GBD7BVNR22SGBTDKMO2SBZZHDXSKZYCP7L", testnet).as_deref(),
            Some("CDAKT2LTVZT7SUOXGCJEP3O67JCQFBR77KMLFG3AEF43L6ZPKYLK7FJ5")
        );
        assert_eq!(
            vault_address(FACTORY, "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5", testnet).as_deref(),
            Some("CBJ55OFHRFBCCXLCBFA72EZDPYH46XOSEFSOFWTISFHMJSUIXOJY4ITK")
        );
        assert_eq!(vault_address(FACTORY, "not an address", testnet), None);
        assert_eq!(vault_address("GBBD", "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5", testnet), None);
    }

    #[test]
    fn credential_values() {
        let creator = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        let supporter = "GBXFXNDLV4LSWA4VB7YIL5GBD7BVNR22SGBTDKMO2SBZZHDXSKZYCP7L";
        assert_eq!(vc_id(creator), format!("sup-{creator}"));
        assert!(vc_id(creator).len() <= 64, "the vault caps vc ids at 64 bytes");
        assert_eq!(did_network(TESTNET_PASSPHRASE), Some("testnet"));
        assert_eq!(did_network(MAINNET_PASSPHRASE), Some("mainnet"));
        assert_eq!(did_network("Standalone Network ; February 2017"), None);

        let data: serde_json::Value = serde_json::from_str(&vc_data("testnet", supporter, creator, "ana", 3)).expect("json");
        assert_eq!(
            data,
            serde_json::json!({
                "@context": ["https://www.w3.org/ns/credentials/v2"],
                "type": ["VerifiableCredential", "CoffeeOnChainSupporter"],
                "credentialSubject": {
                    "id": format!("did:pkh:stellar:testnet:{supporter}"),
                    "creator": creator,
                    "handle": "ana",
                    "minTips": 3
                }
            })
        );
        assert_eq!(
            access_message("ana", supporter, 1_765_000_000),
            format!("CoffeeOnChain exclusive access\nhandle:ana\nwallet:{supporter}\nts:1765000000")
        );
    }

    #[test]
    fn status_round_trips() {
        for status in [CredentialStatus::Pending, CredentialStatus::Issued, CredentialStatus::Failed, CredentialStatus::Revoked] {
            assert_eq!(CredentialStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(CredentialStatus::parse("valid"), None);
    }
}
