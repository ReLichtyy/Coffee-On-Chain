//! Stellar transactions the backend touches for Trustless Work goals: decode
//! and hash an envelope, check that a wallet signed exactly the transaction the
//! backend prepared, sign with a platform key, and read the few fields the
//! goals module verifies (the contract call and the deployed escrow address).
//!
//! Users' transactions are signed by their wallets in the browser; the only
//! keys here are the platform's own (docs/decisiones/0011).

use std::fmt;
use std::sync::Arc;

use ring::digest::{digest, SHA256};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use stellar_xdr::{
    AccountId, AlphaNum12, AlphaNum4, Asset, AssetCode12, AssetCode4, BytesM, ContractId, ContractIdPreimage,
    ContractIdPreimageFromAddress, DecoratedSignature, Hash, HashIdPreimage, HashIdPreimageContractId, HostFunction,
    InvokeContractArgs, InvokeHostFunctionOp, Limits, MuxedAccount, OperationBody, Preconditions, PublicKey, ReadXdr,
    ScAddress, ScMap, ScVal, Signature, SignatureHint, SorobanAuthorizationEntry, SorobanAuthorizedFunction,
    SorobanAuthorizedInvocation, SorobanCredentials, TimeBounds, TimePoint, TransactionEnvelope, TransactionMeta,
    Uint256, WriteXdr,
};
use thiserror::Error;

/// Passphrase of the Stellar test network (docs/decisiones/0001).
pub const TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";
/// Passphrase of the Stellar public network.
pub const MAINNET_PASSPHRASE: &str = "Public Global Stellar Network ; September 2015";

/// Largest XDR the backend decodes. A Soroban transaction with its footprint
/// and auth is a few KB; the HTTP body limit is the first guard.
const MAX_XDR_BYTES: usize = 64 * 1024;
const MAX_XDR_DEPTH: u32 = 500;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TxError {
    #[error("not a valid transaction envelope: {0}")]
    Decode(String),
    #[error("expected a v1 transaction envelope (not v0 or fee bump)")]
    UnsupportedEnvelope,
    #[error("could not encode the transaction: {0}")]
    Encode(String),
    #[error("the transaction already has the maximum number of signatures")]
    TooManySignatures,
    /// The time bounds can never be met (earliest time after the latest).
    #[error("the transaction can never land: {0}")]
    Unlandable(String),
}

/// Network id of `passphrase`: SHA-256 of its bytes. Part of every hash and
/// signature, so a transaction signed for testnet is invalid elsewhere.
pub fn network_id(passphrase: &str) -> [u8; 32] {
    let mut id = [0u8; 32];
    id.copy_from_slice(digest(&SHA256, passphrase.as_bytes()).as_ref());
    id
}

/// Decodes a base64 transaction envelope. Only v1 envelopes are accepted:
/// that is what Trustless Work returns and what wallets sign.
pub fn decode_envelope(xdr: &str) -> Result<TransactionEnvelope, TxError> {
    let limits = Limits {
        depth: MAX_XDR_DEPTH,
        len: MAX_XDR_BYTES,
    };
    let envelope =
        TransactionEnvelope::from_xdr_base64(xdr.trim(), limits).map_err(|e| TxError::Decode(e.to_string()))?;
    match envelope {
        TransactionEnvelope::Tx(_) => Ok(envelope),
        _ => Err(TxError::UnsupportedEnvelope),
    }
}

/// Base64 XDR of `envelope`.
pub fn encode_envelope(envelope: &TransactionEnvelope) -> Result<String, TxError> {
    envelope
        .to_xdr_base64(Limits::none())
        .map_err(|e| TxError::Encode(e.to_string()))
}

/// Transaction hash, as the network and the RPC report it. Signatures are
/// not part of it: the unsigned and the signed copy share the hash.
pub fn tx_hash(envelope: &TransactionEnvelope, network_id: [u8; 32]) -> Result<[u8; 32], TxError> {
    envelope.hash(network_id).map_err(|e| TxError::Encode(e.to_string()))
}

/// Lowercase hex of a hash, the format of explorers and the RPC.
pub fn hex(bytes: &[u8]) -> String {
    use fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        // Writing to a String cannot fail.
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// A 32-byte hash from its lowercase or uppercase hex (the inverse of [`hex`]).
pub fn hash_from_hex(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut hash = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        let pair = std::str::from_utf8(pair).ok()?;
        hash[i] = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(hash)
}

/// Whether `signed` is the transaction `prepared`, whatever signatures each
/// carries. Comparing the whole transaction (source, sequence, fee, time
/// bounds, operations, Soroban data) means a client cannot change the amount,
/// the escrow or anything else after the backend checked it.
pub fn same_transaction(prepared: &TransactionEnvelope, signed: &TransactionEnvelope) -> bool {
    match (prepared, signed) {
        (TransactionEnvelope::Tx(a), TransactionEnvelope::Tx(b)) => a.tx == b.tx,
        _ => false,
    }
}

/// Whether a v1 envelope carries a valid signature of the `G...` account
/// `address` for the network `network_id`: one whose hint is the last 4
/// bytes of the account's key (what the network uses to match it) and that
/// verifies as ed25519 over the transaction hash. Only the account's own
/// key counts, not other signers set on it.
pub fn signed_by(envelope: &TransactionEnvelope, address: &str, network_id: [u8; 32]) -> bool {
    let TransactionEnvelope::Tx(e) = envelope else {
        return false;
    };
    let Some(key) = crate::stellar::account_public_key(address) else {
        return false;
    };
    let Ok(hash) = tx_hash(envelope, network_id) else {
        return false;
    };
    let public = UnparsedPublicKey::new(&ED25519, key);
    e.signatures
        .iter()
        .any(|s| s.hint.0 == key[28..] && public.verify(&hash, s.signature.0.as_slice()).is_ok())
}

/// `G...` source account of a v1 envelope (the account that signs and pays).
pub fn source_account(envelope: &TransactionEnvelope) -> Option<String> {
    let TransactionEnvelope::Tx(e) = envelope else {
        return None;
    };
    Some(muxed_address(&e.tx.source_account))
}

/// Number of signatures on a v1 envelope.
pub fn signature_count(envelope: &TransactionEnvelope) -> usize {
    match envelope {
        TransactionEnvelope::Tx(e) => e.signatures.len(),
        TransactionEnvelope::TxV0(e) => e.signatures.len(),
        TransactionEnvelope::TxFeeBump(e) => e.signatures.len(),
    }
}

/// The single operation of a Soroban contract call, as the checks need it.
pub struct Invocation<'a> {
    pub call: &'a InvokeContractArgs,
    pub auth: &'a [SorobanAuthorizationEntry],
    /// The operation's own source account (`G...`), when it sets one
    /// instead of using the transaction's.
    pub operation_source: Option<String>,
}

/// The contract call of a Soroban transaction: its only operation, an
/// `invokeHostFunction` that invokes a contract. `None` for anything else
/// (several operations, other operation types, contract deploys).
pub fn invocation(envelope: &TransactionEnvelope) -> Option<Invocation<'_>> {
    let TransactionEnvelope::Tx(e) = envelope else {
        return None;
    };
    let [operation] = e.tx.operations.as_slice() else {
        return None;
    };
    let OperationBody::InvokeHostFunction(InvokeHostFunctionOp { host_function, auth }) = &operation.body else {
        return None;
    };
    let HostFunction::InvokeContract(call) = host_function else {
        return None;
    };
    Some(Invocation {
        call,
        auth: auth.as_slice(),
        operation_source: operation.source_account.as_ref().map(muxed_address),
    })
}

/// What the source account authorizes below the operation's own call: the
/// sub-invocations of its authorization entry, empty when the operation
/// carries none. Fails when there is more than one entry, an entry for
/// another address, or one for a call other than the operation's.
pub fn source_auth_subcalls<'a>(invocation: &Invocation<'a>) -> Result<&'a [SorobanAuthorizedInvocation], String> {
    if invocation.auth.len() > 1 {
        return Err(format!("it carries {} authorizations, expected at most 1", invocation.auth.len()));
    }
    let Some(entry) = invocation.auth.first() else {
        return Ok(&[]);
    };
    if !matches!(entry.credentials, SorobanCredentials::SourceAccount) {
        return Err("it carries an authorization for another address".into());
    }
    let root = &entry.root_invocation;
    if !matches!(&root.function, SorobanAuthorizedFunction::ContractFn(args) if args == invocation.call) {
        return Err("its authorization is for a different call".into());
    }
    Ok(root.sub_invocations.as_slice())
}

/// Fee the source account offers to pay, in stroops (resource fee included).
pub fn fee(envelope: &TransactionEnvelope) -> Option<u32> {
    match envelope {
        TransactionEnvelope::Tx(e) => Some(e.tx.fee),
        _ => None,
    }
}

/// `(min_time, max_time)` of the transaction, unix seconds; `max_time` 0
/// means no upper bound. `None` when it has no time bounds at all.
pub fn time_bounds(envelope: &TransactionEnvelope) -> Option<(u64, u64)> {
    let TransactionEnvelope::Tx(e) = envelope else {
        return None;
    };
    let bounds = match &e.tx.cond {
        Preconditions::None => return None,
        Preconditions::Time(bounds) => bounds,
        Preconditions::V2(v2) => v2.time_bounds.as_ref()?,
    };
    Some((bounds.min_time.0, bounds.max_time.0))
}

/// Makes the transaction expire at `limit` (unix seconds) at the latest:
/// sets the upper time bound when there is none (or it is 0, unbounded) or
/// when it is later than `limit`. Changes the hash, so call it before the
/// transaction is signed. Fails when its earliest time is after `limit`.
pub fn cap_max_time(envelope: &mut TransactionEnvelope, limit: u64) -> Result<(), TxError> {
    let TransactionEnvelope::Tx(e) = envelope else {
        return Err(TxError::UnsupportedEnvelope);
    };
    let cap = |bounds: &mut TimeBounds| {
        if bounds.max_time.0 == 0 || bounds.max_time.0 > limit {
            bounds.max_time = TimePoint(limit);
        }
    };
    let unbounded = || TimeBounds {
        min_time: TimePoint(0),
        max_time: TimePoint(limit),
    };
    match &mut e.tx.cond {
        cond @ Preconditions::None => *cond = Preconditions::Time(unbounded()),
        Preconditions::Time(bounds) => cap(bounds),
        Preconditions::V2(v2) => match v2.time_bounds.as_mut() {
            Some(bounds) => cap(bounds),
            None => v2.time_bounds = Some(unbounded()),
        },
    }
    match time_bounds(envelope) {
        Some((min, max)) if min > max => Err(TxError::Unlandable(format!(
            "its earliest time ({min}) is after its latest ({max})"
        ))),
        _ => Ok(()),
    }
}

/// Contract id (`C...`) of the Stellar Asset Contract of `code:issuer` on
/// the network `network_id`: the token contract that holds an asset's
/// balances in Soroban. `None` for an invalid code or issuer.
pub fn asset_contract(code: &str, issuer: &str, network_id: [u8; 32]) -> Option<String> {
    let key = crate::stellar::account_public_key(issuer)?;
    let issuer = AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(key)));
    let bytes = code.as_bytes();
    if !bytes.iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }
    let asset = match bytes.len() {
        1..=4 => {
            let mut asset_code = [0u8; 4];
            asset_code[..bytes.len()].copy_from_slice(bytes);
            Asset::CreditAlphanum4(AlphaNum4 {
                asset_code: AssetCode4(asset_code),
                issuer,
            })
        }
        5..=12 => {
            let mut asset_code = [0u8; 12];
            asset_code[..bytes.len()].copy_from_slice(bytes);
            Asset::CreditAlphanum12(AlphaNum12 {
                asset_code: AssetCode12(asset_code),
                issuer,
            })
        }
        _ => return None,
    };
    contract_id(network_id, ContractIdPreimage::Asset(asset))
}

/// Contract id (`C...`) of the native asset's (XLM) Stellar Asset Contract
/// on the network `network_id`.
pub fn native_asset_contract(network_id: [u8; 32]) -> Option<String> {
    contract_id(network_id, ContractIdPreimage::Asset(Asset::Native))
}

/// Contract id (`C...`) that a contract (or account) `deployer` gets when it
/// deploys with `salt` on the network `network_id` (`deploy_v2` and the
/// deployer's `with_current_contract(salt)` in Soroban).
pub fn deployed_contract_id(deployer: &ScAddress, salt: [u8; 32], network_id: [u8; 32]) -> Option<String> {
    contract_id(
        network_id,
        ContractIdPreimage::Address(ContractIdPreimageFromAddress {
            address: deployer.clone(),
            salt: Uint256(salt),
        }),
    )
}

/// SHA-256 of the `HashIdPreimage::ContractId` of `preimage`, as a strkey.
fn contract_id(network_id: [u8; 32], preimage: ContractIdPreimage) -> Option<String> {
    let preimage = HashIdPreimage::ContractId(HashIdPreimageContractId {
        network_id: Hash(network_id),
        contract_id_preimage: preimage,
    });
    let encoded = preimage.to_xdr(Limits::none()).ok()?;
    let mut id = [0u8; 32];
    id.copy_from_slice(digest(&SHA256, &encoded).as_ref());
    Some(ScAddress::Contract(ContractId(Hash(id))).to_string())
}

fn muxed_address(account: &MuxedAccount) -> String {
    let key = match account {
        MuxedAccount::Ed25519(key) => key.clone(),
        MuxedAccount::MuxedEd25519(muxed) => muxed.ed25519.clone(),
    };
    ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(key))).to_string()
}

/// Value of a `u32` argument.
pub fn u32_value(value: &ScVal) -> Option<u32> {
    match value {
        ScVal::U32(n) => Some(*n),
        _ => None,
    }
}

/// Value of a `bool` argument.
pub fn bool_value(value: &ScVal) -> Option<bool> {
    match value {
        ScVal::Bool(b) => Some(*b),
        _ => None,
    }
}

/// Text of a string or symbol value.
pub fn text_value(value: &ScVal) -> Option<String> {
    match value {
        ScVal::String(s) => Some(s.0.to_utf8_string_lossy()),
        ScVal::Symbol(s) => Some(s.0.to_utf8_string_lossy()),
        _ => None,
    }
}

/// Field `name` of a struct encoded as an `ScMap` with symbol keys (how a
/// Soroban `#[contracttype]` struct is stored).
pub fn map_field<'a>(map: &'a ScMap, name: &str) -> Option<&'a ScVal> {
    map.0.iter().find_map(|entry| match &entry.key {
        ScVal::Symbol(key) if key.0.as_slice() == name.as_bytes() => Some(&entry.val),
        _ => None,
    })
}

/// Value of an `i128` argument.
pub fn i128_value(value: &ScVal) -> Option<i128> {
    match value {
        ScVal::I128(parts) => Some((i128::from(parts.hi) << 64) | i128::from(parts.lo)),
        _ => None,
    }
}

/// Strkey of an address argument.
pub fn address_value(value: &ScVal) -> Option<String> {
    match value {
        ScVal::Address(address) => Some(address.to_string()),
        _ => None,
    }
}

/// Return value of a confirmed Soroban transaction, from its result meta.
pub fn return_value(meta: &TransactionMeta) -> Option<&ScVal> {
    match meta {
        TransactionMeta::V3(m) => m.soroban_meta.as_ref().map(|s| &s.return_value),
        TransactionMeta::V4(m) => m.soroban_meta.as_ref().and_then(|s| s.return_value.as_ref()),
        _ => None,
    }
}

/// Address of the escrow a Trustless Work deploy created. Its deployer
/// (`tw_new_single_release_escrow`) returns `(Address, Val)`: the new
/// contract and the result of its initializer.
pub fn deployed_contract(return_value: &ScVal) -> Option<String> {
    let first = match return_value {
        ScVal::Vec(Some(items)) => items.first()?,
        other => other,
    };
    match first {
        ScVal::Address(address @ ScAddress::Contract(_)) => Some(address.to_string()),
        _ => None,
    }
}

/// The secret seed is not a valid `S...` key. Never carries the value.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("not a valid Stellar secret seed (expected S..., 56 characters)")]
pub struct InvalidSecret;

/// A platform account the backend signs with (approver, release signer,
/// dispute resolver). Debug and logs show only the public address.
#[derive(Clone)]
pub struct PlatformKey {
    key: Arc<Ed25519KeyPair>,
    address: String,
}

impl PlatformKey {
    pub fn from_secret(secret: &str) -> Result<Self, InvalidSecret> {
        let seed = stellar_strkey::ed25519::PrivateKey::from_string(secret.trim()).map_err(|_| InvalidSecret)?;
        Self::from_seed(&seed.0)
    }

    pub fn from_seed(seed: &[u8; 32]) -> Result<Self, InvalidSecret> {
        let key = Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| InvalidSecret)?;
        let public: [u8; 32] = key.public_key().as_ref().try_into().map_err(|_| InvalidSecret)?;
        let address = ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(public)))).to_string();
        Ok(Self {
            key: Arc::new(key),
            address,
        })
    }

    /// The `G...` address of this key.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Adds this key's signature to `envelope` for the network `network_id`.
    pub fn sign(&self, envelope: &mut TransactionEnvelope, network_id: [u8; 32]) -> Result<(), TxError> {
        let hash = tx_hash(envelope, network_id)?;
        let signature = self.key.sign(&hash);
        let public = self.key.public_key().as_ref();
        let mut hint = [0u8; 4];
        hint.copy_from_slice(&public[public.len() - 4..]);
        let decorated = DecoratedSignature {
            hint: SignatureHint(hint),
            signature: Signature(
                BytesM::try_from(signature.as_ref().to_vec()).map_err(|e| TxError::Encode(e.to_string()))?,
            ),
        };
        let TransactionEnvelope::Tx(e) = envelope else {
            return Err(TxError::UnsupportedEnvelope);
        };
        let mut signatures = e.signatures.to_vec();
        signatures.push(decorated);
        e.signatures = signatures.try_into().map_err(|_| TxError::TooManySignatures)?;
        Ok(())
    }

    /// Whether `signature` over `hash` is this key's (tests and checks).
    #[cfg(test)]
    pub fn verifies(&self, hash: &[u8; 32], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ED25519, self.key.public_key().as_ref())
            .verify(hash, signature)
            .is_ok()
    }
}

impl fmt::Debug for PlatformKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformKey").field("address", &self.address).finish_non_exhaustive()
    }
}

#[cfg(test)]
pub mod test_support {
    //! Builders for transactions shaped like the ones Trustless Work returns.

    use stellar_xdr::{
        Int128Parts, Memo, Operation, ScMapEntry, ScString, ScSymbol, SequenceNumber, SorobanAuthorizedFunction,
        SorobanAuthorizedInvocation, SorobanCredentials, Transaction, TransactionExt, TransactionV1Envelope, VecM,
    };

    use super::*;

    /// A v1 envelope from `source` calling `function(args)` on `contract`.
    pub fn call_envelope(source: &PlatformKey, contract: &str, function: &str, args: Vec<ScVal>, seq: i64) -> TransactionEnvelope {
        let source_key = crate::stellar::account_public_key(source.address()).expect("account key");
        let contract_address: ScAddress = contract.parse().expect("contract address");
        let op = Operation {
            source_account: None,
            body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                host_function: HostFunction::InvokeContract(InvokeContractArgs {
                    contract_address,
                    function_name: ScSymbol(function.try_into().expect("symbol")),
                    args: args.try_into().expect("args"),
                }),
                auth: VecM::default(),
            }),
        };
        TransactionEnvelope::Tx(TransactionV1Envelope {
            tx: Transaction {
                source_account: MuxedAccount::Ed25519(Uint256(source_key)),
                fee: 100,
                seq_num: SequenceNumber(seq),
                cond: Preconditions::None,
                memo: Memo::None,
                operations: vec![op].try_into().expect("ops"),
                ext: TransactionExt::V0,
            },
            signatures: VecM::default(),
        })
    }

    pub fn address_arg(address: &str) -> ScVal {
        ScVal::Address(address.parse().expect("address"))
    }

    pub fn i128_arg(value: i128) -> ScVal {
        // Two's complement split, the inverse of `i128_value`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        ScVal::I128(Int128Parts {
            hi: (value >> 64) as i64,
            lo: value as u64,
        })
    }

    /// Return value of the deployer: `(Address, Val)`.
    pub fn deploy_return(contract: &str) -> ScVal {
        let address: ScAddress = contract.parse().expect("contract");
        ScVal::Vec(Some(vec![ScVal::Address(address), ScVal::Void].try_into().expect("vec")))
    }

    pub fn unused_hash() -> Hash {
        Hash([0; 32])
    }

    /// The v1 transaction inside `envelope`, to tweak it in tests.
    pub fn tx_mut(envelope: &mut TransactionEnvelope) -> &mut Transaction {
        let TransactionEnvelope::Tx(e) = envelope else { panic!("v1 envelope") };
        &mut e.tx
    }

    /// The invoke operation of `envelope`, to tweak it in tests.
    pub fn invoke_mut(envelope: &mut TransactionEnvelope) -> &mut InvokeHostFunctionOp {
        let mut ops = tx_mut(envelope).operations.iter_mut();
        let Some(Operation {
            body: OperationBody::InvokeHostFunction(op),
            ..
        }) = ops.next()
        else {
            panic!("invoke operation")
        };
        op
    }

    /// Adds the auth entry a simulation returns when the source account is
    /// the one that authorizes the call: same invocation, no sub-calls.
    pub fn with_source_auth(mut envelope: TransactionEnvelope) -> TransactionEnvelope {
        let op = invoke_mut(&mut envelope);
        let HostFunction::InvokeContract(call) = &op.host_function else { panic!("contract call") };
        let entry = SorobanAuthorizationEntry {
            credentials: SorobanCredentials::SourceAccount,
            root_invocation: SorobanAuthorizedInvocation {
                function: SorobanAuthorizedFunction::ContractFn(call.clone()),
                sub_invocations: VecM::default(),
            },
        };
        op.auth = vec![entry].try_into().expect("auth");
        envelope
    }

    pub fn u32_arg(value: u32) -> ScVal {
        ScVal::U32(value)
    }

    pub fn symbol(name: &str) -> ScVal {
        ScVal::Symbol(ScSymbol(name.try_into().expect("symbol")))
    }

    pub fn string_arg(text: &str) -> ScVal {
        ScVal::String(ScString(text.try_into().expect("string")))
    }

    /// A struct as Soroban stores it: a map with symbol keys, sorted.
    pub fn struct_val(fields: Vec<(&str, ScVal)>) -> ScVal {
        let mut fields = fields;
        fields.sort_by(|a, b| a.0.cmp(b.0));
        let entries: Vec<ScMapEntry> = fields
            .into_iter()
            .map(|(name, val)| ScMapEntry { key: symbol(name), val })
            .collect();
        ScVal::Map(Some(ScMap(entries.try_into().expect("map"))))
    }

    /// `Map<Address, i128>` as the escrow's `resolve_dispute` takes it.
    pub fn distributions_arg(distributions: &[(String, i128)]) -> ScVal {
        let mut sorted = distributions.to_vec();
        sorted.sort();
        let entries: Vec<ScMapEntry> = sorted
            .iter()
            .map(|(address, amount)| ScMapEntry {
                key: address_arg(address),
                val: i128_arg(*amount),
            })
            .collect();
        ScVal::Map(Some(ScMap(entries.try_into().expect("map"))))
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    const ESCROW: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";

    fn key(seed: u8) -> PlatformKey {
        PlatformKey::from_seed(&[seed; 32]).expect("key")
    }

    #[test]
    fn network_id_of_testnet() {
        // Well-known testnet network id.
        assert_eq!(
            hex(&network_id(TESTNET_PASSPHRASE)),
            "cee0302d59844d32bdca915c8203dd44b33fbb7edc19051ea37abedf28ecd472"
        );
    }

    #[test]
    fn parses_secret_seeds_without_echoing_them() {
        let seed = [9u8; 32];
        let secret = stellar_strkey::Unredacted(stellar_strkey::ed25519::PrivateKey(seed)).to_string();
        assert!(secret.starts_with('S') && secret.len() == 56, "{secret}");
        let key = PlatformKey::from_secret(&format!("  {secret}\n")).expect("valid");
        assert_eq!(key.address(), PlatformKey::from_seed(&seed).expect("seed").address());
        assert!(key.address().starts_with('G'));
        assert!(!format!("{key:?}").contains(&secret));

        let address = key.address().to_string();
        for bad in ["not-a-seed", address.as_str(), &secret[..55]] {
            let err = PlatformKey::from_secret(bad).expect_err(bad);
            assert!(!err.to_string().contains(bad), "{err}");
        }
        assert!(PlatformKey::from_secret("").is_err());
    }

    #[test]
    fn signs_and_round_trips() {
        let platform = key(7);
        let mut envelope = call_envelope(&platform, ESCROW, "release_funds", vec![address_arg(platform.address())], 1);
        let id = network_id(TESTNET_PASSPHRASE);
        let hash = tx_hash(&envelope, id).expect("hash");

        platform.sign(&mut envelope, id).expect("sign");
        assert_eq!(signature_count(&envelope), 1);
        // Signing does not change the hash.
        assert_eq!(tx_hash(&envelope, id).expect("hash"), hash);

        let TransactionEnvelope::Tx(e) = &envelope else { panic!("v1") };
        assert!(platform.verifies(&hash, e.signatures[0].signature.0.as_slice()));
        assert!(!key(8).verifies(&hash, e.signatures[0].signature.0.as_slice()));

        let decoded = decode_envelope(&encode_envelope(&envelope).expect("encode")).expect("decode");
        assert_eq!(decoded, envelope);
    }

    #[test]
    fn signed_by_checks_the_accounts_own_signature() {
        let wallet = key(7);
        let id = network_id(TESTNET_PASSPHRASE);
        let unsigned = call_envelope(&wallet, ESCROW, "fund_escrow", vec![i128_arg(5)], 1);
        assert!(!signed_by(&unsigned, wallet.address(), id), "no signature");

        let mut signed = unsigned.clone();
        wallet.sign(&mut signed, id).expect("sign");
        assert!(signed_by(&signed, wallet.address(), id));
        // For another network, or by another account: not the wallet's.
        assert!(!signed_by(&signed, wallet.address(), network_id(MAINNET_PASSPHRASE)));
        let mut by_other = unsigned.clone();
        key(8).sign(&mut by_other, id).expect("sign");
        assert!(!signed_by(&by_other, wallet.address(), id));

        // The wallet's hint with bytes that do not verify.
        let mut forged = signed.clone();
        let TransactionEnvelope::Tx(e) = &mut forged else { panic!("v1") };
        let mut signatures = e.signatures.to_vec();
        signatures[0].signature = Signature(BytesM::try_from(vec![7u8; 64]).expect("bytes"));
        e.signatures = signatures.try_into().expect("signatures");
        assert!(!signed_by(&forged, wallet.address(), id));

        // A valid signature under another key's hint is not matched.
        let mut wrong_hint = signed;
        let TransactionEnvelope::Tx(e) = &mut wrong_hint else { panic!("v1") };
        let mut signatures = e.signatures.to_vec();
        signatures[0].hint = SignatureHint([0; 4]);
        e.signatures = signatures.try_into().expect("signatures");
        assert!(!signed_by(&wrong_hint, wallet.address(), id));
        assert!(!signed_by(&unsigned, ESCROW, id), "a contract has no key");
    }

    #[test]
    fn same_transaction_ignores_signatures_only() {
        let platform = key(7);
        let id = network_id(TESTNET_PASSPHRASE);
        let prepared = call_envelope(&platform, ESCROW, "fund_escrow", vec![i128_arg(5)], 1);
        let mut signed = prepared.clone();
        platform.sign(&mut signed, id).expect("sign");
        assert!(same_transaction(&prepared, &signed));

        let other_amount = call_envelope(&platform, ESCROW, "fund_escrow", vec![i128_arg(6)], 1);
        assert!(!same_transaction(&prepared, &other_amount));
        let other_seq = call_envelope(&platform, ESCROW, "fund_escrow", vec![i128_arg(5)], 2);
        assert!(!same_transaction(&prepared, &other_seq));
    }

    #[test]
    fn reads_contract_calls_and_values() {
        let platform = key(7);
        let envelope = call_envelope(
            &platform,
            ESCROW,
            "fund_escrow",
            vec![address_arg(platform.address()), ScVal::Void, i128_arg(25_000_000)],
            1,
        );
        assert_eq!(source_account(&envelope).as_deref(), Some(platform.address()));
        let call = invocation(&envelope).expect("call").call;
        assert_eq!(call.contract_address.to_string(), ESCROW);
        assert_eq!(call.function_name.0.to_utf8_string_lossy(), "fund_escrow");
        assert_eq!(address_value(&call.args[0]).as_deref(), Some(platform.address()));
        assert_eq!(i128_value(&call.args[2]), Some(25_000_000));
        assert_eq!(i128_value(&i128_arg(-3)), Some(-3));
        assert_eq!(i128_value(&i128_arg(i128::MAX)), Some(i128::MAX));
        assert_eq!(i128_value(&ScVal::Void), None);
    }

    #[test]
    fn reads_the_deployed_escrow() {
        assert_eq!(deployed_contract(&deploy_return(ESCROW)).as_deref(), Some(ESCROW));
        assert_eq!(deployed_contract(&address_arg(ESCROW)).as_deref(), Some(ESCROW));
        // An account is not an escrow.
        let account = key(1);
        assert_eq!(deployed_contract(&address_arg(account.address())), None);
        assert_eq!(deployed_contract(&ScVal::Void), None);
    }

    #[test]
    fn rejects_garbage_xdr() {
        assert!(matches!(decode_envelope("not xdr"), Err(TxError::Decode(_))));
        assert!(matches!(decode_envelope(""), Err(TxError::Decode(_))));
    }

    #[test]
    fn usdc_asset_contract_on_testnet() {
        // Circle's testnet USDC and its well-known Stellar Asset Contract.
        let issuer = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        assert_eq!(
            asset_contract("USDC", issuer, network_id(TESTNET_PASSPHRASE)).as_deref(),
            Some("CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA")
        );
        assert_ne!(
            asset_contract("USDC", issuer, network_id(MAINNET_PASSPHRASE)).as_deref(),
            Some("CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA")
        );
        assert_eq!(asset_contract("", issuer, network_id(TESTNET_PASSPHRASE)), None);
        assert_eq!(asset_contract("USDC", ESCROW, network_id(TESTNET_PASSPHRASE)), None);
    }

    #[test]
    fn caps_the_latest_time() {
        let platform = key(7);
        let mut envelope = call_envelope(&platform, ESCROW, "fund_escrow", vec![], 1);
        assert_eq!(time_bounds(&envelope), None);
        cap_max_time(&mut envelope, 500).expect("cap");
        assert_eq!(time_bounds(&envelope), Some((0, 500)));
        // Later limits never extend it; earlier ones shorten it.
        cap_max_time(&mut envelope, 900).expect("cap");
        assert_eq!(time_bounds(&envelope), Some((0, 500)));
        cap_max_time(&mut envelope, 300).expect("cap");
        assert_eq!(time_bounds(&envelope), Some((0, 300)));

        tx_mut(&mut envelope).cond = Preconditions::Time(TimeBounds {
            min_time: TimePoint(400),
            max_time: TimePoint(0),
        });
        let err = cap_max_time(&mut envelope, 300).expect_err("min after max");
        assert!(matches!(err, TxError::Unlandable(_)), "{err}");
        assert_eq!(fee(&envelope), Some(100));
    }

    #[test]
    fn reads_the_invocation_and_its_auth() {
        let platform = key(7);
        let envelope = with_source_auth(call_envelope(&platform, ESCROW, "dispute_escrow", vec![address_arg(platform.address())], 1));
        let invocation = invocation(&envelope).expect("invocation");
        assert_eq!(invocation.auth.len(), 1);
        assert_eq!(invocation.operation_source, None);
        assert_eq!(text_value(&symbol("Escrow")).as_deref(), Some("Escrow"));
        assert_eq!(text_value(&string_arg("hola")).as_deref(), Some("hola"));
        assert_eq!(u32_value(&u32_arg(3)), Some(3));
        assert_eq!(bool_value(&ScVal::Bool(true)), Some(true));
        let ScVal::Map(Some(map)) = struct_val(vec![("b", ScVal::U32(2)), ("a", ScVal::U32(1))]) else { panic!("map") };
        assert_eq!(map_field(&map, "b"), Some(&ScVal::U32(2)));
        assert_eq!(map_field(&map, "c"), None);
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0x00, 0xab, 0xff]), "00abff");
        let hash = [0xab; 32];
        assert_eq!(hash_from_hex(&hex(&hash)), Some(hash));
        assert_eq!(hash_from_hex("abc"), None);
        assert_eq!(hash_from_hex(&"zz".repeat(32)), None);
        let _ = unused_hash();
    }
}
