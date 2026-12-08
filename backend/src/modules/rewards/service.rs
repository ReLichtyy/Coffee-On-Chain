//! Supporter credential use cases (docs/decisiones/0012).
//!
//! - Where a wallet stands with a creator: tips given (from the indexed
//!   `tip` events) worth at least one coffee at the creator's price, the
//!   creator's threshold and its credential.
//! - Claim: when the wallet gave enough tips, the platform (the ACTA issuer
//!   account) sponsors the wallet's ACTA vault if it has none and issues the
//!   credential into it. ACTA builds both transactions; the backend pins
//!   every field with [`verify`], signs them with the issuer key and sends
//!   them through its own RPC. The supporter signs nothing.
//! - Exclusive content: for a wallet that signed the access message (SEP-53
//!   or Cavos) and holds an issued credential, or for the creator's owner.
//!
//! The database says who holds a credential: a row turns `issued` only once
//! the backend saw its own issue transaction land. The chain is read only to
//! honor a revocation by the holder, when the exclusive content is asked for.
//!
//! Two kinds of exclusion:
//! - The issuing lock: everything the issuer signs and sends goes one at a
//!   time, since every transaction is paid by the same issuer account and two
//!   senders would race on its sequence number. It is released once the issue
//!   is sent: confirming it is only reading the RPC. The next sender first
//!   waits for the last transaction the issuer sent (a vault deploy or an
//!   issue) to land, fail or expire: the next one would take its sequence
//!   number.
//! - The row: one claim (or read that settles a pending credential) at a time
//!   per (creator, supporter), from the start of the claim until its issue is
//!   confirmed. A second claim for the same row never builds another issue.
//!
//! Every credential costs the issuer XLM (a vault and ACTA's fee), so new
//! attempts stop at a daily cap per creator and in all, and while the issuer's
//! balance is under a floor (docs/decisiones/0012, "Qué cuesta").

use std::collections::HashSet;
use std::sync::{Mutex as StdMutex, PoisonError};
use std::time::Duration;

use stellar_xdr::TransactionEnvelope;
use tokio::sync::Mutex;

use super::acta::{self, ActaApi, ActaError, IssueRequest, VcStatus};
use super::chain::{RewardsChain, SendError, TxStatus};
use super::model::{
    access_message, did_network, vault_address, vc_data, vc_id, wallet_did, Credential, CredentialStatus,
    CredentialView, ExclusiveRequest, ExclusiveView, MessageScheme, StoredTx, SupporterView,
};
use super::repository::CredentialRepository;
use super::verify::{self, ExpectedDeploy, ExpectedIssue};
use crate::clock::unix_now;
use crate::error::{ApiError, RepoError};
use crate::modules::creators::model::CreatorRecord;
use crate::modules::creators::profile::check_fresh;
use crate::modules::creators::repository::CreatorRepository;
use crate::modules::tips::repository::TipRepository;
use crate::stellar::{account_public_key, canonical_address, decode_signature, verify_cavos_message, verify_signed_message};
use crate::stellar_tx::{
    cap_max_time, decode_envelope, encode_envelope, hash_from_hex, hex, native_asset_contract, network_id, time_bounds,
    tx_hash, PlatformKey,
};

/// Issuer transactions expire this long after they are signed, so an
/// attempt that did not land is known to be dead soon after.
pub const ISSUER_TX_TTL_SECS: i64 = 5 * 60;
/// A stored transaction the RPC does not know is given up this long after
/// its latest valid time (it may have landed in the last ledger).
const LANDING_GRACE_SECS: i64 = 2 * 60;
/// How long an `issued` credential is trusted before the vault is asked
/// again whether the holder revoked it.
pub const REVOCATION_CHECK_SECS: i64 = 5 * 60;
/// Most credential attempts (each one may cost a vault and ACTA's fee) in
/// any 24 hours, across every creator.
pub const MAX_ATTEMPTS_PER_DAY: u32 = 200;
/// Most credential attempts for one creator in any 24 hours: a creator can
/// tip themselves from new wallets for free (the tips come back to them), so
/// this is what bounds the XLM one creator can burn per day.
pub const MAX_ATTEMPTS_PER_CREATOR_PER_DAY: u32 = 15;
/// Smallest tip that counts toward any threshold, whatever the creator's
/// price: 1 USDC (7 decimals). Keeps a creator with a tiny price from
/// making credentials cost almost nothing to farm.
pub const MIN_COUNTED_TIP: i128 = 10_000_000;
/// A pending credential with no signed issue this long after its attempt
/// last moved is given up: the claim that started it is gone (the request
/// was dropped or the server restarted mid-attempt).
pub const STALE_PENDING_SECS: i64 = 10 * 60;
const DAY_SECS: i64 = 24 * 60 * 60;
/// The issuer starts no new attempt while its XLM balance (reserves
/// included) is under this: 50 XLM.
pub const ISSUER_MIN_BALANCE_STROOPS: i64 = 500_000_000;
/// How long a claim waits for the one ahead of it (which may be waiting for
/// the network) before it answers `rate_limited`.
pub const LOCK_WAIT: Duration = Duration::from_secs(5);
/// The `Retry-After` of a claim that did not get its turn.
const BUSY_RETRY_SECS: u64 = 5;

/// What the backend needs to issue credentials: ACTA, the RPC and the issuer
/// key. `None` in the service when rewards are off.
pub struct Runtime<A, X> {
    pub acta: A,
    pub chain: X,
    /// Sponsors every vault and issues every credential.
    pub issuer: PlatformKey,
    pub issuer_did: String,
    /// ACTA's vault factory (`C...`).
    pub factory: String,
    /// `testnet` or `mainnet`, as in the DIDs.
    network: &'static str,
    network_id: [u8; 32],
    /// XLM's token contract: the vault charges its issuance fee in it.
    xlm_token: String,
}

impl<A, X> Runtime<A, X> {
    /// Fails on a network ACTA does not serve.
    pub fn new(
        acta: A,
        chain: X,
        issuer: PlatformKey,
        issuer_did: String,
        factory: String,
        network_passphrase: &str,
    ) -> Result<Self, String> {
        let network = did_network(network_passphrase)
            .ok_or_else(|| format!("ACTA serves testnet and mainnet only, not {network_passphrase:?}"))?;
        let network_id = network_id(network_passphrase);
        let xlm_token = native_asset_contract(network_id).ok_or("could not derive the XLM token contract")?;
        Ok(Self {
            acta,
            chain,
            issuer,
            issuer_did,
            factory,
            network,
            network_id,
            xlm_token,
        })
    }
}

/// How long to wait for a sent transaction to show up on the RPC.
#[derive(Debug, Clone, Copy)]
pub struct Confirmation {
    pub attempts: u32,
    pub interval: Duration,
}

impl Default for Confirmation {
    fn default() -> Self {
        // A ledger closes every ~5 s; 30 s covers a few of them.
        Self {
            attempts: 30,
            interval: Duration::from_secs(1),
        }
    }
}

/// A transaction the issuer sent (a vault deploy or an issue), while its
/// fate is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SentTx {
    hash: [u8; 32],
    /// Its `maxTime`: after it, it can no longer land.
    expires_at: i64,
}

/// What the part of a claim under the issuing lock left to do.
enum Step {
    /// The credential is final (issued, or it already was).
    Done,
    /// The issue was sent: confirm it, without the lock.
    Confirm(SentTx),
    /// The stored issue can no longer land: build a new one.
    NewAttempt,
}

/// What sending a transaction did.
enum Sent {
    /// The RPC already shows it landed.
    Landed,
    /// The RPC took it: confirm it.
    Taken,
}

/// The (creator, supporter) rows a claim or a settling read is working on.
#[derive(Default)]
struct BusyRows(StdMutex<HashSet<(String, String)>>);

impl BusyRows {
    /// The row, unless another claim or read holds it.
    fn try_take(&self, creator: &str, supporter: &str) -> Option<RowGuard<'_>> {
        let key = (creator.to_owned(), supporter.to_owned());
        let taken = self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone());
        // Never build a guard for a row someone else holds: dropping it would free their row.
        if taken {
            Some(RowGuard { rows: self, key })
        } else {
            None
        }
    }
}

/// Holds a row until dropped, also when the request is cancelled midway.
struct RowGuard<'a> {
    rows: &'a BusyRows,
    key: (String, String),
}

impl Drop for RowGuard<'_> {
    fn drop(&mut self) {
        self.rows.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.key);
    }
}

pub struct RewardsService<R, C, T, A, X> {
    credentials: R,
    creators: C,
    tips: T,
    runtime: Option<Runtime<A, X>>,
    confirmation: Confirmation,
    /// Wall clock read again after waiting for the lock.
    clock: fn() -> i64,
    /// The issuing lock (see the module docs).
    lock: Mutex<()>,
    lock_wait: Duration,
    rows: BusyRows,
    /// The transaction the issuer sent last (vault deploy or issue), until it
    /// is seen to land, fail or expire: the next transaction the issuer signs
    /// would take the same sequence number.
    last_sent: StdMutex<Option<SentTx>>,
}

impl<R, C, T, A, X> RewardsService<R, C, T, A, X>
where
    R: CredentialRepository,
    C: CreatorRepository,
    T: TipRepository,
    A: ActaApi,
    X: RewardsChain,
{
    pub fn new(credentials: R, creators: C, tips: T, runtime: Option<Runtime<A, X>>) -> Self {
        Self {
            credentials,
            creators,
            tips,
            runtime,
            confirmation: Confirmation::default(),
            clock: unix_now,
            lock: Mutex::new(()),
            lock_wait: LOCK_WAIT,
            rows: BusyRows::default(),
            last_sent: StdMutex::new(None),
        }
    }

    #[cfg(test)]
    pub fn with_confirmation(mut self, confirmation: Confirmation) -> Self {
        self.confirmation = confirmation;
        self
    }

    #[cfg(test)]
    pub fn with_lock_wait(mut self, lock_wait: Duration) -> Self {
        self.lock_wait = lock_wait;
        self
    }

    fn runtime(&self) -> Result<&Runtime<A, X>, ApiError> {
        self.runtime.as_ref().ok_or(ApiError::RewardsUnavailable)
    }

    // ------------------------------------------------------------- reads

    /// `GET /api/creators/{handle}/supporter?wallet=G...`. Works with
    /// rewards off. Never asks ACTA anything (a revocation is checked when
    /// the exclusive content is asked for): anyone can call it for any
    /// wallet, and ACTA's calls count against the key's shared quota.
    pub async fn standing(&self, handle: &str, wallet: Option<&str>, now: i64) -> Result<SupporterView, ApiError> {
        let wallet = account(wallet)?;
        let record = self.record(handle).await?;
        let credential = match self.credentials.get(&record.owner, &wallet).await? {
            Some(credential) => Some(self.settle_pending(credential, now).await?),
            None => None,
        };
        self.view(&record, &wallet, credential.as_ref()).await
    }

    /// Settles a pending credential nobody is working on, so the page never
    /// waits on one forever: its issue landed (`issued`), failed on-chain or
    /// expired unseen past [`LANDING_GRACE_SECS`] (`failed`), or it has no
    /// signed issue and its attempt has not moved for
    /// [`STALE_PENDING_SECS`] (`failed`: the claim that started it is gone).
    /// A `failed` credential can be claimed again. Only reads the RPC (never
    /// sends), and skips the row while a claim holds it: that claim settles it.
    async fn settle_pending(&self, credential: Credential, now: i64) -> Result<Credential, ApiError> {
        let (Some(rt), CredentialStatus::Pending) = (&self.runtime, credential.status) else {
            return Ok(credential);
        };
        let (creator, supporter) = (credential.creator.as_str(), credential.supporter.as_str());
        let Some(_row) = self.rows.try_take(creator, supporter) else {
            return Ok(credential);
        };
        // Read again under the row: a claim may have settled it just before.
        let Some(credential) = self.credentials.get(creator, supporter).await? else {
            return Err(RepoError::Corrupt("a credential vanished while settling it".into()).into());
        };
        if credential.status != CredentialStatus::Pending {
            return Ok(credential);
        }
        let failure = match &credential.tx {
            None if now.saturating_sub(credential.updated_at) > STALE_PENDING_SECS => Some("attempt abandoned before its issue was signed"),
            None => None,
            Some(tx) => {
                let Some(hash) = hash_from_hex(&tx.hash) else {
                    return Err(RepoError::Corrupt(format!("issue transaction {}: bad hash", tx.hash)).into());
                };
                match rt.chain.transaction(hash).await {
                    Ok(TxStatus::Success { .. }) => {
                        self.credentials.mark_issued(creator, supporter, now).await?;
                        tracing::info!(%creator, %supporter, tx = %tx.hash, "supporter credential issued");
                        None
                    }
                    Ok(TxStatus::Failed) => Some("issue transaction failed on-chain"),
                    Ok(TxStatus::NotFound) if now > tx.expires_at.saturating_add(LANDING_GRACE_SECS) => {
                        Some("issue transaction expired unseen")
                    }
                    Ok(TxStatus::NotFound) => None,
                    Err(err) => {
                        // A read: the stored state is still right, only not newer.
                        tracing::warn!(tx = %tx.hash, error = %err, "could not check a pending issue transaction");
                        return Ok(credential);
                    }
                }
            }
        };
        if let Some(reason) = failure {
            tracing::warn!(%creator, %supporter, reason, "gave up a pending supporter credential; it can be claimed again");
            self.credentials.mark_failed(creator, supporter, reason, now).await?;
        }
        let settled = self.credentials.get(creator, supporter).await?;
        settled.ok_or_else(|| RepoError::Corrupt("a credential vanished while settling it".into()).into())
    }

    /// `POST /api/creators/{handle}/exclusive`: the exclusive content, for
    /// the wallet that signed the access message at `request.ts` if it is
    /// the creator's owner or holds an issued credential.
    pub async fn exclusive(&self, handle: &str, request: &ExclusiveRequest, now: i64) -> Result<ExclusiveView, ApiError> {
        let wallet = account(Some(&request.wallet))?;
        let record = self.record(handle).await?;
        check_fresh(request.ts, now)?;
        let signature = decode_signature(&request.signature).ok_or(ApiError::InvalidSignature)?;
        let message = access_message(&record.handle, &wallet, request.ts);
        let valid = match request.scheme {
            MessageScheme::Sep53 => verify_signed_message(&wallet, &message, &signature),
            MessageScheme::Cavos => verify_cavos_message(&wallet, &message, &signature),
        };
        if !valid {
            return Err(ApiError::InvalidSignature);
        }

        // The owner always reads their own content (the editor loads it).
        if wallet != record.owner {
            let credential = match self.credentials.get(&record.owner, &wallet).await? {
                Some(credential) => self.refresh_revocation(credential, now).await?,
                None => return Err(ApiError::NoCredential),
            };
            if credential.status != CredentialStatus::Issued {
                return Err(ApiError::NoCredential);
            }
        }
        let rewards = self.creators.rewards(&record.handle).await?.unwrap_or_default();
        Ok(ExclusiveView {
            text: rewards.exclusive_text,
            url: rewards.exclusive_url,
        })
    }

    // ------------------------------------------------------------- claim

    /// `POST /api/creators/{handle}/supporter`: issues the credential if the
    /// wallet gave enough tips. Idempotent: an issued (or revoked) credential
    /// is returned as is, a pending one is checked and finished (its stored
    /// issue sent again while it can land), a failed one is tried again.
    /// A claim that waits more than [`LOCK_WAIT`] for the one ahead of it, or
    /// finds another claim working on the same row before its issue was sent,
    /// answers `rate_limited`; one that finds the same row's issue confirming
    /// returns it pending. A new attempt over a daily cap or with the issuer
    /// under its floor answers `rewards_paused`.
    pub async fn claim(&self, handle: &str, wallet: &str, now: i64) -> Result<SupporterView, ApiError> {
        let wallet = account(Some(wallet))?;
        let record = self.record(handle).await?;
        let rt = self.runtime()?;
        let Some(_row) = self.rows.try_take(&record.owner, &wallet) else {
            return self.busy_row(&record, &wallet).await;
        };
        let step = {
            let Ok(_issuing) = tokio::time::timeout(self.lock_wait, self.lock.lock()).await else {
                tracing::warn!(creator = %record.owner, supporter = %wallet, "another claim holds the issuing lock; asking the client to retry");
                return Err(busy());
            };
            let now = now.max((self.clock)());
            self.send_step(rt, &record, &wallet, now).await?
            // The issuing lock is released here: confirming only reads the
            // RPC, and the row (still held) keeps other claims of this wallet out.
        };
        if let Step::Confirm(sent) = step {
            let now = now.max((self.clock)());
            self.confirm_issue(rt, &record.owner, &wallet, sent, now).await?;
        }
        let credential = self.credentials.get(&record.owner, &wallet).await?;
        self.view(&record, &wallet, credential.as_ref()).await
    }

    /// The answer to a claim whose row another claim holds: a final credential
    /// (issued or revoked) as is, the pending one once its issue is sent (that
    /// claim confirms it), else a retry. Never the row's `failed` from an
    /// earlier attempt: the claim holding it is about to try again, and the
    /// page would show an error for a claim that is still working.
    async fn busy_row(&self, record: &CreatorRecord, wallet: &str) -> Result<SupporterView, ApiError> {
        let credential = self.credentials.get(&record.owner, wallet).await?;
        let shown = |c: &Credential| match c.status {
            CredentialStatus::Issued | CredentialStatus::Revoked => true,
            CredentialStatus::Pending => c.tx.is_some(),
            CredentialStatus::Failed => false,
        };
        match &credential {
            Some(c) if shown(c) => self.view(record, wallet, credential.as_ref()).await,
            _ => {
                tracing::warn!(creator = %record.owner, supporter = %wallet, "another claim of this wallet is building its credential; asking the client to retry");
                Err(busy())
            }
        }
    }

    /// Under the issuing lock: everything up to sending the issue.
    async fn send_step(&self, rt: &Runtime<A, X>, record: &CreatorRecord, wallet: &str, now: i64) -> Result<Step, ApiError> {
        match self.credentials.get(&record.owner, wallet).await? {
            Some(c) if matches!(c.status, CredentialStatus::Issued | CredentialStatus::Revoked) => return Ok(Step::Done),
            Some(Credential {
                status: CredentialStatus::Pending,
                tx: Some(tx),
                creator,
                supporter,
                ..
            }) => match self.resume(rt, &creator, &supporter, &tx, now).await? {
                Step::NewAttempt => {}
                step => return Ok(step),
            },
            _ => {}
        }
        let (threshold, tips) = self.counts(record, wallet).await?;
        if tips < threshold {
            return Err(ApiError::NotEligible(format!(
                "this wallet gave {tips} of the {threshold} tips of at least one coffee (and at least 1 USDC) this creator asks for"
            )));
        }
        self.check_budget(rt, record, wallet, now).await?;
        self.wait_for_last_sent(rt, now).await?;
        self.attempt(rt, record, wallet, threshold, now).await
    }

    /// Refuses a new attempt over a daily cap or with the issuer's balance
    /// under [`ISSUER_MIN_BALANCE_STROOPS`]: each one may cost a vault and
    /// ACTA's fee, and wallets that tip themselves are cheap to make.
    async fn check_budget(&self, rt: &Runtime<A, X>, record: &CreatorRecord, wallet: &str, now: i64) -> Result<(), ApiError> {
        let since = now.saturating_sub(DAY_SECS);
        let all = self.credentials.attempts_since(None, since).await?;
        if all >= MAX_ATTEMPTS_PER_DAY {
            tracing::error!(attempts = all, cap = MAX_ATTEMPTS_PER_DAY, supporter = %wallet, "daily cap of credential attempts reached; refusing new claims");
            return Err(ApiError::RewardsPaused);
        }
        let creator = record.owner.as_str();
        let mine = self.credentials.attempts_since(Some(creator), since).await?;
        if mine >= MAX_ATTEMPTS_PER_CREATOR_PER_DAY {
            tracing::error!(%creator, attempts = mine, cap = MAX_ATTEMPTS_PER_CREATOR_PER_DAY, supporter = %wallet, "daily cap of credential attempts for this creator reached; refusing new claims");
            return Err(ApiError::RewardsPaused);
        }
        let issuer = rt.issuer.address();
        let balance = match rt.chain.xlm_balance(issuer).await {
            Ok(balance) => balance,
            Err(err) => {
                tracing::error!(%issuer, error = %err, "could not read the issuer's XLM balance; not issuing");
                return Err(ApiError::Chain("could not check the issuer account; try again in a minute".into()));
            }
        };
        if balance < ISSUER_MIN_BALANCE_STROOPS {
            tracing::error!(%issuer, balance, floor = ISSUER_MIN_BALANCE_STROOPS, "the issuer account is under its XLM floor; refusing new claims until it is funded");
            return Err(ApiError::RewardsPaused);
        }
        Ok(())
    }

    /// Checks the stored issue transaction of a pending attempt and sends it
    /// again while it can still land: [`Step::Done`] when it landed (now
    /// issued), [`Step::Confirm`] when it was sent again, [`Step::NewAttempt`]
    /// when it can no longer land (now failed).
    async fn resume(&self, rt: &Runtime<A, X>, creator: &str, supporter: &str, tx: &StoredTx, now: i64) -> Result<Step, ApiError> {
        let corrupt = |what: String| RepoError::Corrupt(format!("issue transaction {}: {what}", tx.hash));
        let hash = hash_from_hex(&tx.hash).ok_or_else(|| corrupt("bad hash".into()))?;
        match self.status(rt, hash).await? {
            TxStatus::Success { .. } => {
                self.credentials.mark_issued(creator, supporter, now).await?;
                tracing::info!(%creator, %supporter, tx = %tx.hash, "an earlier issue landed");
                return Ok(Step::Done);
            }
            TxStatus::Failed => {
                self.credentials.mark_failed(creator, supporter, "issue transaction failed on-chain", now).await?;
                return Ok(Step::NewAttempt);
            }
            TxStatus::NotFound => {}
        }
        if now > tx.expires_at.saturating_add(LANDING_GRACE_SECS) {
            self.credentials.mark_failed(creator, supporter, "issue transaction expired unseen", now).await?;
            return Ok(Step::NewAttempt);
        }
        if now > tx.expires_at {
            return Err(ApiError::Chain(format!(
                "transaction {} expired a moment ago and may still show up; try again in a couple of minutes",
                tx.hash
            )));
        }
        // Still valid: the same transaction again, never a second one.
        let envelope = decode_envelope(&tx.signed_xdr).map_err(|e| corrupt(e.to_string()))?;
        let sent = SentTx {
            hash,
            expires_at: tx.expires_at,
        };
        match self.send_once(rt, &envelope, sent).await {
            Ok(Sent::Landed) => {
                self.credentials.mark_issued(creator, supporter, now).await?;
                Ok(Step::Done)
            }
            Ok(Sent::Taken) => Ok(Step::Confirm(sent)),
            Err(err @ ApiError::TransactionFailed(_)) => {
                self.credentials.mark_failed(creator, supporter, &err.to_string(), now).await?;
                Ok(Step::NewAttempt)
            }
            Err(err) => Err(err),
        }
    }

    /// A new attempt: the vault (if missing), then the issue, sent but not
    /// confirmed ([`Step::Confirm`]). Leaves the row `issued` (the vault
    /// already held it), `failed`, or `pending` with its signed transaction.
    async fn attempt(
        &self,
        rt: &Runtime<A, X>,
        record: &CreatorRecord,
        wallet: &str,
        threshold: u32,
        now: i64,
    ) -> Result<Step, ApiError> {
        let creator = record.owner.as_str();
        let vault = vault_address(&rt.factory, wallet, rt.network_id)
            .ok_or_else(|| ApiError::InvalidWallet(format!("no ACTA vault address for {wallet}")))?;
        let vc_id = vc_id(creator);
        if !self.credentials.start_attempt(creator, wallet, &vc_id, &vault, now).await? {
            return Err(RepoError::Corrupt(format!("credential of {wallet} for {creator} is already final")).into());
        }
        let fail = |err: ApiError| async move {
            tracing::warn!(%creator, supporter = %wallet, error = %err, "could not issue a supporter credential");
            self.credentials.mark_failed(creator, wallet, &err.to_string(), now).await?;
            Err::<Step, ApiError>(err)
        };

        if let Err(err) = self.ensure_vault(rt, wallet, &vault, now).await {
            return fail(err).await;
        }
        let envelope = match self.signed_issue(rt, record, wallet, &vault, &vc_id, threshold, now).await {
            Ok(Some(envelope)) => envelope,
            Ok(None) => {
                // The vault already holds `sup-<creator>`: most likely ours,
                // from before this database (or a lost row). The wallet is
                // eligible right now, so it is recorded as issued.
                tracing::warn!(%creator, supporter = %wallet, %vc_id, "the vault already holds this credential; recorded as issued");
                self.credentials.mark_issued(creator, wallet, now).await?;
                return Ok(Step::Done);
            }
            Err(err) => return fail(err).await,
        };
        let hash = tx_hash(&envelope, rt.network_id).map_err(|e| ApiError::Acta(e.to_string()))?;
        let stored = StoredTx {
            hash: hex(&hash),
            signed_xdr: encode_envelope(&envelope).map_err(|e| ApiError::Acta(e.to_string()))?,
            // The envelope's own maxTime: ACTA may have set one earlier than ours.
            expires_at: max_time(&envelope)?,
        };
        // Stored before it is sent: a later claim finds this transaction
        // instead of building a second one.
        self.credentials.store_tx(creator, wallet, &stored, now).await?;
        let sent = SentTx {
            hash,
            expires_at: stored.expires_at,
        };
        match self.send_once(rt, &envelope, sent).await {
            Ok(Sent::Landed) => {
                self.credentials.mark_issued(creator, wallet, now).await?;
                tracing::info!(%creator, supporter = %wallet, tx = %stored.hash, "supporter credential issued");
                Ok(Step::Done)
            }
            Ok(Sent::Taken) => Ok(Step::Confirm(sent)),
            Err(err @ ApiError::TransactionFailed(_)) => fail(err).await,
            Err(err) => {
                tracing::warn!(%creator, supporter = %wallet, tx = %stored.hash, error = %err, "issue not taken by the RPC; it stays pending");
                Err(err)
            }
        }
    }

    /// Without the issuing lock: waits for a sent issue to land or fail, and
    /// records the outcome. Unseen in time, the row stays `pending` with its
    /// transaction (a later read or claim settles it).
    async fn confirm_issue(&self, rt: &Runtime<A, X>, creator: &str, supporter: &str, sent: SentTx, now: i64) -> Result<(), ApiError> {
        let tx = hex(&sent.hash);
        match self.confirm(rt, sent.hash).await {
            Ok(()) => {
                self.forget_last_sent(sent.hash);
                self.credentials.mark_issued(creator, supporter, now).await?;
                tracing::info!(%creator, %supporter, %tx, "supporter credential issued");
                Ok(())
            }
            Err(err @ ApiError::TransactionFailed(_)) => {
                self.forget_last_sent(sent.hash);
                tracing::warn!(%creator, %supporter, %tx, error = %err, "the issue failed on-chain");
                self.credentials.mark_failed(creator, supporter, &err.to_string(), now).await?;
                Err(err)
            }
            Err(err) => {
                tracing::warn!(%creator, %supporter, %tx, error = %err, "issue sent but not confirmed yet");
                Err(err)
            }
        }
    }

    /// Deploys the wallet's vault, sponsored by the issuer, unless it already
    /// exists on-chain or ACTA reports it already exists.
    ///
    /// Checking on-chain first avoids calling ACTA's `/sponsored-vault/create`
    /// for a supporter who already has a vault (retry or second creator): on
    /// testnet, ACTA returns `400 bad_request` instead of `409` when the vault
    /// is already deployed.
    async fn ensure_vault(&self, rt: &Runtime<A, X>, wallet: &str, vault: &str, now: i64) -> Result<(), ApiError> {
        if rt.chain.vault_exists(vault).await.map_err(|e| ApiError::Chain(e.to_string()))? {
            return Ok(());
        }
        let did_uri = wallet_did(rt.network, wallet);
        let unsigned = match acta::prepare_sponsored_vault(&rt.acta, &rt.factory, rt.issuer.address(), wallet, &did_uri).await {
            Ok(xdr) => xdr,
            Err(ActaError::AlreadyExists(_)) => return Ok(()),
            Err(err) => return Err(acta_error("vault", &err)),
        };
        let expected = ExpectedDeploy {
            issuer: rt.issuer.address(),
            factory: &rt.factory,
            owner: wallet,
            did_uri: &did_uri,
            expires_by: u64::try_from(expiry(now)).unwrap_or(0),
        };
        let envelope = signed(rt, &unsigned, now, "vault", |e| verify::check_vault_deploy(e, &expected))?;
        let sent = SentTx {
            hash: tx_hash(&envelope, rt.network_id).map_err(|e| ApiError::Acta(e.to_string()))?,
            expires_at: max_time(&envelope)?,
        };
        self.send_and_confirm(rt, &envelope, sent).await?;
        tracing::info!(supporter = %wallet, tx = %hex(&sent.hash), "ACTA vault deployed");
        Ok(())
    }

    /// The issue transaction, checked and signed; `None` when ACTA reports
    /// the vault already holds a credential with that id.
    #[allow(clippy::too_many_arguments)]
    async fn signed_issue(
        &self,
        rt: &Runtime<A, X>,
        record: &CreatorRecord,
        wallet: &str,
        vault: &str,
        vc_id: &str,
        threshold: u32,
        now: i64,
    ) -> Result<Option<TransactionEnvelope>, ApiError> {
        let data = vc_data(rt.network, wallet, &record.owner, &record.handle, threshold);
        let request = IssueRequest {
            factory: &rt.factory,
            owner: wallet,
            vc_id,
            vc_data: &data,
            issuer: rt.issuer.address(),
            issuer_did: &rt.issuer_did,
        };
        let unsigned = match acta::prepare_issue(&rt.acta, &request).await {
            Ok(xdr) => xdr,
            Err(ActaError::AlreadyExists(_)) => return Ok(None),
            Err(err) => return Err(acta_error("issue", &err)),
        };
        let expected = ExpectedIssue {
            issuer: rt.issuer.address(),
            issuer_did: &rt.issuer_did,
            vault,
            vc_id,
            fee_token: &rt.xlm_token,
            expires_by: u64::try_from(expiry(now)).unwrap_or(0),
        };
        signed(rt, &unsigned, now, "issue", |e| verify::check_issue(e, &expected)).map(Some)
    }

    // ------------------------------------------------------------ chain

    async fn status(&self, rt: &Runtime<A, X>, hash: [u8; 32]) -> Result<TxStatus, ApiError> {
        rt.chain.transaction(hash).await.map_err(|e| ApiError::Chain(e.to_string()))
    }

    /// Sends `signed` (unless it already landed) and polls the RPC until it
    /// succeeds or fails. For the vault deploy, under the issuing lock: the
    /// issue right after it needs the next sequence number. Unconfirmed, it
    /// stays the last one sent, so the next sender waits for it.
    async fn send_and_confirm(&self, rt: &Runtime<A, X>, signed: &TransactionEnvelope, sent: SentTx) -> Result<(), ApiError> {
        if let Sent::Landed = self.send_once(rt, signed, sent).await? {
            return Ok(());
        }
        let confirmed = self.confirm(rt, sent.hash).await;
        if matches!(confirmed, Ok(()) | Err(ApiError::TransactionFailed(_))) {
            self.forget_last_sent(sent.hash);
        }
        confirmed
    }

    /// Sends `signed` unless the RPC already knows how it ended. Whatever the
    /// issuer sends is remembered as the last one sent until it is seen to
    /// land, fail or expire ([`Self::wait_for_last_sent`]), or the RPC says it
    /// never queued it.
    async fn send_once(&self, rt: &Runtime<A, X>, signed: &TransactionEnvelope, sent: SentTx) -> Result<Sent, ApiError> {
        let hash = sent.hash;
        let failed = || ApiError::TransactionFailed(format!("transaction {} failed", hex(&hash)));
        match self.status(rt, hash).await? {
            TxStatus::Success { .. } => return Ok(Sent::Landed),
            TxStatus::Failed => return Err(failed()),
            TxStatus::NotFound => {}
        }
        // Before sending: once it is out it may sit in the network's queue,
        // whatever the RPC answers.
        *self.last_sent.lock().unwrap_or_else(PoisonError::into_inner) = Some(sent);
        let Err(err) = rt.chain.send(signed).await else {
            return Ok(Sent::Taken);
        };
        // The RPC may refuse a transaction that landed anyway (a duplicate):
        // it has the last word.
        let outcome = match self.status(rt, hash).await? {
            TxStatus::Success { .. } => Ok(Sent::Landed),
            TxStatus::Failed => Err(failed()),
            TxStatus::NotFound => match err {
                // This envelope can never land (`txBadSeq`, `txTooLate`...):
                // the attempt is over, the next claim builds a new one.
                SendError::Rejected(reason) => {
                    tracing::warn!(tx = %hex(&hash), %reason, "the network refused the transaction");
                    Err(ApiError::TransactionFailed(format!("transaction {} was refused by the network", hex(&hash))))
                }
                // Not queued: nothing of it is in flight, and the same
                // envelope can be sent again while it is valid.
                SendError::NotTaken(reason) => {
                    tracing::warn!(tx = %hex(&hash), %reason, "the RPC is busy and did not queue the transaction");
                    self.forget_last_sent(hash);
                    return Err(ApiError::Chain(format!(
                        "the RPC is busy and did not take transaction {}; claim again in a moment",
                        hex(&hash)
                    )));
                }
                SendError::Unknown(reason) => {
                    tracing::warn!(tx = %hex(&hash), %reason, "the RPC did not take the transaction");
                    return Err(ApiError::Chain(format!(
                        "the RPC did not take transaction {}; claim again to retry",
                        hex(&hash)
                    )));
                }
            },
        };
        // Landed, failed or refused for good: it no longer holds the sequence.
        self.forget_last_sent(hash);
        outcome
    }

    /// Polls the RPC until a sent transaction succeeds or fails.
    async fn confirm(&self, rt: &Runtime<A, X>, hash: [u8; 32]) -> Result<(), ApiError> {
        let attempts = self.confirmation.attempts.max(1);
        for attempt in 1..=attempts {
            match self.status(rt, hash).await? {
                TxStatus::Success { .. } => return Ok(()),
                TxStatus::Failed => return Err(ApiError::TransactionFailed(format!("transaction {} failed", hex(&hash)))),
                TxStatus::NotFound if attempt < attempts => tokio::time::sleep(self.confirmation.interval).await,
                TxStatus::NotFound => {}
            }
        }
        Err(ApiError::Chain(format!(
            "transaction {} was sent but is not confirmed yet; claim again to check",
            hex(&hash)
        )))
    }

    /// Under the issuing lock, before the issuer signs anything new: waits
    /// for the transaction it sent last (vault deploy or issue) to land, fail
    /// or expire. While that one is in the network's queue, a new transaction
    /// would take the same sequence number and never land. Still unseen after
    /// the confirmation window: `rate_limited`, and nothing new is started.
    async fn wait_for_last_sent(&self, rt: &Runtime<A, X>, now: i64) -> Result<(), ApiError> {
        let Some(last) = *self.last_sent.lock().unwrap_or_else(PoisonError::into_inner) else {
            return Ok(());
        };
        let attempts = self.confirmation.attempts.max(1);
        for attempt in 1..=attempts {
            if now.max((self.clock)()) > last.expires_at {
                break;
            }
            match self.status(rt, last.hash).await? {
                TxStatus::Success { .. } | TxStatus::Failed => break,
                TxStatus::NotFound if attempt < attempts => tokio::time::sleep(self.confirmation.interval).await,
                TxStatus::NotFound => {
                    tracing::warn!(tx = %hex(&last.hash), "the issuer's last transaction is still unconfirmed; not signing a new one yet");
                    return Err(busy());
                }
            }
        }
        self.forget_last_sent(last.hash);
        Ok(())
    }

    /// Forgets the last transaction sent if it is still `hash` (a newer one stays).
    fn forget_last_sent(&self, hash: [u8; 32]) {
        let mut last = self.last_sent.lock().unwrap_or_else(PoisonError::into_inner);
        if last.is_some_and(|l| l.hash == hash) {
            *last = None;
        }
    }

    // ---------------------------------------------------------- helpers

    /// An `issued` credential not checked for [`REVOCATION_CHECK_SECS`] is
    /// checked against the vault; a revocation there turns it `revoked`. If
    /// ACTA cannot answer, the database stands (it is the source of truth).
    async fn refresh_revocation(&self, mut credential: Credential, now: i64) -> Result<Credential, ApiError> {
        let Some(rt) = &self.runtime else {
            return Ok(credential);
        };
        let fresh = credential.checked_at.is_some_and(|at| now - at < REVOCATION_CHECK_SECS);
        if credential.status != CredentialStatus::Issued || fresh {
            return Ok(credential);
        }
        let (creator, supporter) = (credential.creator.clone(), credential.supporter.clone());
        match acta::verify_vc(&rt.acta, &rt.factory, &supporter, &credential.vc_id).await {
            Ok(VcStatus::Revoked) => {
                tracing::info!(%creator, %supporter, "the holder revoked the supporter credential");
                self.credentials.mark_revoked(&creator, &supporter, now).await?;
                credential.status = CredentialStatus::Revoked;
            }
            Ok(VcStatus::Valid) => self.credentials.mark_checked(&creator, &supporter, now).await?,
            Ok(other) => {
                tracing::warn!(%creator, %supporter, status = ?other, "the vault does not show the credential as valid; keeping the issued record");
                self.credentials.mark_checked(&creator, &supporter, now).await?;
            }
            Err(err) => {
                // Checked anyway: an ACTA outage must not make every read
                // call it again.
                tracing::warn!(%creator, %supporter, error = %err, "could not check the credential for a revocation");
                self.credentials.mark_checked(&creator, &supporter, now).await?;
            }
        }
        credential.checked_at = Some(now);
        Ok(credential)
    }

    async fn record(&self, handle: &str) -> Result<CreatorRecord, ApiError> {
        self.creators.by_handle(handle).await?.ok_or(ApiError::CreatorNotFound)
    }

    /// Who is eligible, in one place (the claim and every read use it): the
    /// creator's threshold now, and the tips `wallet` gave it of at least the
    /// price of one coffee and at least [`MIN_COUNTED_TIP`]. A smaller tip
    /// does not count, or wallets tipping one stroop (or a creator with a tiny
    /// price tipping themselves) would claim credentials the issuer pays for.
    async fn counts(&self, record: &CreatorRecord, wallet: &str) -> Result<(u32, u32), ApiError> {
        let threshold = self.creators.rewards(&record.handle).await?.unwrap_or_default().threshold;
        let floor = coffee_price(record)?.max(MIN_COUNTED_TIP);
        let tips = self.tips.count_at_least(&record.owner, wallet, floor).await?;
        Ok((threshold, tips))
    }

    async fn view(&self, record: &CreatorRecord, wallet: &str, credential: Option<&Credential>) -> Result<SupporterView, ApiError> {
        let (threshold, tips) = self.counts(record, wallet).await?;
        Ok(SupporterView {
            threshold,
            tips,
            eligible: tips >= threshold,
            credential: credential.map(CredentialView::from),
        })
    }
}

/// A claim that did not get its turn: the client retries in a moment.
fn busy() -> ApiError {
    ApiError::RateLimited {
        retry_after_secs: BUSY_RETRY_SECS,
    }
}

/// `wallet` as a canonical `G...` account, or `invalid_wallet`.
fn account(wallet: Option<&str>) -> Result<String, ApiError> {
    let raw = wallet.map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Err(ApiError::InvalidWallet("wallet is required".into()));
    }
    canonical_address(raw)
        .filter(|address| account_public_key(address).is_some())
        .ok_or_else(|| ApiError::InvalidWallet(format!("{raw} is not a Stellar account (G...)")))
}

/// The creator's price of one coffee. The contract refuses a price under 1,
/// so anything else in the row is corrupt (and would make every tip count).
fn coffee_price(record: &CreatorRecord) -> Result<i128, RepoError> {
    match record.price.parse::<i128>() {
        Ok(price) if price >= 1 => Ok(price),
        _ => Err(RepoError::Corrupt(format!("creator {}: price {:?} is not a positive i128", record.handle, record.price))),
    }
}

/// Latest valid time (unix seconds) of an issuer transaction signed at `now`.
fn expiry(now: i64) -> i64 {
    now.saturating_add(ISSUER_TX_TTL_SECS)
}

/// The `maxTime` of a transaction [`signed`] returned (always set there).
fn max_time(envelope: &TransactionEnvelope) -> Result<i64, ApiError> {
    time_bounds(envelope)
        .and_then(|(_, max)| i64::try_from(max).ok())
        .filter(|max| *max > 0)
        .ok_or_else(|| ApiError::Acta("signed a transaction without an expiry".into()))
}

/// Decodes a transaction ACTA built, caps its expiry, runs `check` on it and
/// signs it with the issuer key. A transaction that fails the check is never
/// signed. What was wrong (addresses, amounts) goes to the log only; the
/// browser gets a fixed `acta_error` message.
fn signed<A, X>(
    rt: &Runtime<A, X>,
    unsigned: &str,
    now: i64,
    what: &str,
    check: impl FnOnce(&TransactionEnvelope) -> Result<(), String>,
) -> Result<TransactionEnvelope, ApiError> {
    let refuse = |problem: String| {
        tracing::error!(what, %problem, "refused to sign an ACTA transaction");
        ApiError::Acta(format!("refused to sign the {what} transaction it returned"))
    };
    let mut envelope = decode_envelope(unsigned).map_err(|e| refuse(format!("unreadable: {e}")))?;
    cap_max_time(&mut envelope, u64::try_from(expiry(now)).unwrap_or(0)).map_err(|e| refuse(e.to_string()))?;
    check(&envelope).map_err(refuse)?;
    rt.issuer.sign(&mut envelope, rt.network_id).map_err(|e| {
        tracing::error!(what, error = %e, "could not sign an ACTA transaction");
        ApiError::Acta(format!("could not sign the {what} transaction"))
    })?;
    Ok(envelope)
}

/// ACTA's own text goes to the log only; the browser gets ours.
fn acta_error(what: &str, err: &ActaError) -> ApiError {
    tracing::error!(what, error = %err, "ACTA request failed");
    let reason = match err {
        ActaError::Rejected { status, code, .. } => format!("refused to prepare the {what} ({status} {code})"),
        ActaError::Transport(_) => format!("could not be reached to prepare the {what}"),
        ActaError::Unexpected(_) => format!("gave an unexpected answer for the {what}"),
        ActaError::AlreadyExists(code) => format!("reported {code} for the {what}"),
    };
    ApiError::Acta(reason)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;
    use sqlx::sqlite::SqlitePool;
    use tokio::sync::Semaphore;
    use stellar_xdr::{
        AccountId, BytesM, PublicKey, ScAddress, ScBytes, ScVal, SorobanAuthorizedFunction, SorobanAuthorizedInvocation,
        Uint256, VecM,
    };

    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;
    use crate::modules::creators::repository::{self as creators_repo, SqliteCreatorRepository};
    use crate::modules::creators::rewards::Rewards;
    use crate::modules::rewards::acta::mock::MockActa;
    use crate::modules::rewards::chain::mock::{MockRewardsChain, Outcome};
    use crate::modules::rewards::repository::SqliteCredentialRepository;
    use crate::modules::tips::model::NewTip;
    use crate::modules::tips::repository::{self as tips_repo, SqliteTipRepository};
    use crate::stellar::{cavos_message_bytes, sep53_hash};
    use crate::stellar_tx::test_support::{address_arg, call_envelope, i128_arg, invoke_mut, string_arg, with_source_auth};
    use crate::stellar_tx::{invocation, TESTNET_PASSPHRASE};

    const FACTORY: &str = "CDRFQRIP4FA3WMPWCSAM3XEY6EM6EGKRYZRSCSVZ5NHCF6AGEVR2XEPQ";
    const ISSUER_DID: &str = "did:stellar:testnet:issuer";
    const FEE_DEST: &str = "GAP7AUGY2Q2NKIHJ2XMZAGVHD7KDF2UAUEPXE5HRXL7BOXRWDHXHG6IY";
    const DEPLOY: &str = "/contracts/sponsored-vault/create";
    const ISSUE: &str = "/contracts/vc/issue";
    const VERIFY: &str = "/contracts/vault/verify-vc";
    /// Ana's price of one coffee: 1 USDC.
    const PRICE: i128 = 10_000_000;

    type Service = RewardsService<
        SqliteCredentialRepository,
        SqliteCreatorRepository,
        SqliteTipRepository,
        MockActa,
        MockRewardsChain,
    >;

    /// A wallet that signs messages like Freighter (SEP-53) or Cavos.
    struct Wallet {
        key: Ed25519KeyPair,
        address: String,
    }

    impl Wallet {
        fn new(seed: u8) -> Self {
            let key = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("seed");
            let public: [u8; 32] = key.public_key().as_ref().try_into().expect("key");
            let address = ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(public)))).to_string();
            Self { key, address }
        }

        fn sep53(&self, message: &str) -> String {
            BASE64.encode(self.key.sign(&sep53_hash(message)).as_ref())
        }

        fn cavos(&self, message: &str) -> String {
            BASE64.encode(self.key.sign(&cavos_message_bytes(message)).as_ref())
        }
    }

    struct World {
        service: Service,
        pool: SqlitePool,
        issuer: PlatformKey,
        creator: Wallet,
        fan: Wallet,
    }

    impl World {
        fn rt(&self) -> &Runtime<MockActa, MockRewardsChain> {
            self.service.runtime.as_ref().expect("rewards on")
        }

        fn acta(&self) -> &MockActa {
            &self.rt().acta
        }

        fn chain(&self) -> &MockRewardsChain {
            &self.rt().chain
        }

        /// `count` tips of one coffee (the creator's price).
        async fn tips(&self, from: &Wallet, count: u32) {
            self.tips_of(from, count, PRICE).await;
        }

        async fn tips_of(&self, from: &Wallet, count: u32, amount: i128) {
            let mut conn = self.pool.acquire().await.expect("connection");
            let first: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tips").fetch_one(&mut *conn).await.expect("count");
            let first = u32::try_from(first).expect("count");
            for i in first..first + count {
                let tip = NewTip {
                    event_id: format!("{:019}-{:010}", 100 + i, i),
                    creator: self.creator.address.clone(),
                    supporter: from.address.clone(),
                    amount,
                    coffees: 1,
                    message: String::new(),
                    ledger: 1,
                    closed_at: "2026-12-07T12:00:00Z".into(),
                    tx_hash: "00".repeat(32),
                };
                tips_repo::insert(&mut conn, &tip).await.expect("tip");
            }
        }

        async fn set_threshold(&self, threshold: u32) {
            let rewards = Rewards {
                threshold,
                exclusive_text: Some("Gracias por el apoyo".into()),
                exclusive_url: Some("https://x.example/vip".into()),
            };
            let repo = SqliteCreatorRepository::new(self.pool.clone());
            assert!(repo.save_rewards("ana", &rewards, 1).await.expect("rewards"));
        }

        fn vault(&self, owner: &str) -> String {
            vault_address(FACTORY, owner, network_id(TESTNET_PASSPHRASE)).expect("vault")
        }

        /// The vault deploy as ACTA prepares it.
        fn deploy_xdr(&self, owner: &str) -> String {
            let args = vec![
                address_arg(self.issuer.address()),
                address_arg(owner),
                string_arg(&format!("did:pkh:stellar:testnet:{owner}")),
                ScVal::Bytes(ScBytes(BytesM::try_from(vec![0u8; 32]).expect("salt"))),
            ];
            encode_envelope(&with_source_auth(call_envelope(&self.issuer, FACTORY, "deploy_sponsored", args, 7)))
                .expect("xdr")
        }

        /// The issue as ACTA prepares it, with the vault's fee transfer.
        fn issue_xdr(&self, owner: &str, vc_id: &str, fee: i128) -> String {
            self.issue_xdr_at(owner, vc_id, fee, 8)
        }

        /// Same, with the issuer's sequence number `seq` (a new hash).
        fn issue_xdr_at(&self, owner: &str, vc_id: &str, fee: i128, seq: i64) -> String {
            let vault = self.vault(owner);
            let args = vec![
                string_arg(vc_id),
                string_arg("ciphertext-from-acta"),
                address_arg(&vault),
                address_arg(self.issuer.address()),
                string_arg(ISSUER_DID),
            ];
            let mut envelope = with_source_auth(call_envelope(&self.issuer, &vault, "issue", args, seq));
            let xlm = native_asset_contract(network_id(TESTNET_PASSPHRASE)).expect("xlm");
            let transfer = call_envelope(
                &self.issuer,
                &xlm,
                "transfer",
                vec![address_arg(self.issuer.address()), address_arg(FEE_DEST), i128_arg(fee)],
                1,
            );
            let fee_call = SorobanAuthorizedInvocation {
                function: SorobanAuthorizedFunction::ContractFn(invocation(&transfer).expect("call").call.clone()),
                sub_invocations: VecM::default(),
            };
            let op = invoke_mut(&mut envelope);
            let mut auth = op.auth.to_vec();
            auth[0].root_invocation.sub_invocations = vec![fee_call].try_into().expect("subs");
            op.auth = auth.try_into().expect("auth");
            encode_envelope(&envelope).expect("xdr")
        }

        fn answer_good(&self, owner: &str) {
            let vc = vc_id(&self.creator.address);
            self.acta().answer(DEPLOY, vec![Ok(json!({ "xdr": self.deploy_xdr(owner), "network": "testnet" }))]);
            self.acta().answer(ISSUE, vec![Ok(json!({ "xdr": self.issue_xdr(owner, &vc, 50_000_000), "network": "testnet" }))]);
        }

        /// `count` credential rows touched at `at` for `creator`, as earlier
        /// attempts by other wallets would leave them.
        async fn attempts(&self, creator: &str, count: u32, at: i64) {
            for i in 0..count {
                sqlx::query(
                    "INSERT INTO supporter_credentials (creator, supporter, vc_id, vault, status, created_at, updated_at) \
                     VALUES (?, ?, 'sup', 'CVAULT', 'failed', ?, ?)",
                )
                .bind(creator)
                .bind(format!("GSYBIL{i}"))
                .bind(at)
                .bind(at)
                .execute(&self.pool)
                .await
                .expect("attempt");
            }
        }

        async fn credential(&self) -> Option<Credential> {
            SqliteCredentialRepository::new(self.pool.clone())
                .get(&self.creator.address, &self.fan.address)
                .await
                .expect("get")
        }

        fn access(&self, wallet: &Wallet, scheme: MessageScheme, ts: i64) -> ExclusiveRequest {
            let message = access_message("ana", &wallet.address, ts);
            let signature = match scheme {
                MessageScheme::Sep53 => wallet.sep53(&message),
                MessageScheme::Cavos => wallet.cavos(&message),
            };
            ExclusiveRequest {
                wallet: wallet.address.clone(),
                ts,
                scheme,
                signature,
            }
        }
    }

    async fn world(on: bool) -> World {
        world_priced(on, PRICE).await
    }

    /// A world where Ana's coffee costs `price`.
    async fn world_priced(on: bool, price: i128) -> World {
        let pool = connect_in_memory().await;
        let creator = Wallet::new(1);
        let fan = Wallet::new(5);
        let mut conn = pool.acquire().await.expect("connection");
        let record = NewCreator {
            owner: creator.address.clone(),
            handle: "ana".into(),
            price,
            event_id: "0000000000000000001-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        creators_repo::insert(&mut conn, &record).await.expect("creator");
        drop(conn);
        let issuer = PlatformKey::from_seed(&[2; 32]).expect("issuer");
        let runtime = on.then(|| {
            Runtime::new(
                MockActa::default(),
                MockRewardsChain::default(),
                issuer.clone(),
                ISSUER_DID.into(),
                FACTORY.into(),
                TESTNET_PASSPHRASE,
            )
            .expect("runtime")
        });
        let service = RewardsService::new(
            SqliteCredentialRepository::new(pool.clone()),
            SqliteCreatorRepository::new(pool.clone()),
            SqliteTipRepository::new(pool.clone()),
            runtime,
        )
        .with_confirmation(Confirmation {
            attempts: 2,
            interval: Duration::from_millis(0),
        })
        .with_lock_wait(Duration::from_millis(20));
        World {
            service,
            pool,
            issuer,
            creator,
            fan,
        }
    }

    fn now() -> i64 {
        unix_now()
    }

    #[tokio::test]
    async fn standing_counts_tips_against_the_threshold() {
        let w = world(false).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!(view, SupporterView { threshold: 3, tips: 0, eligible: false, credential: None });

        w.tips(&w.fan, 3).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.threshold, view.tips, view.eligible), (3, 3, true));
        w.set_threshold(4).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.threshold, view.tips, view.eligible), (4, 3, false));

        for bad in [None, Some(""), Some("nope"), Some(FACTORY)] {
            let err = w.service.standing("ana", bad, now()).await.expect_err("invalid");
            assert!(matches!(err, ApiError::InvalidWallet(_)), "{bad:?}: {err:?}");
        }
        let err = w.service.standing("nobody", Some(&w.fan.address), now()).await.expect_err("unknown");
        assert!(matches!(err, ApiError::CreatorNotFound));
    }

    #[tokio::test]
    async fn claiming_with_rewards_off_is_unavailable() {
        let w = world(false).await;
        w.tips(&w.fan, 3).await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("off");
        assert!(matches!(err, ApiError::RewardsUnavailable), "{err:?}");
        // A bad wallet is still a 400, not a 503.
        let err = w.service.claim("ana", "nope", now()).await.expect_err("bad wallet");
        assert!(matches!(err, ApiError::InvalidWallet(_)), "{err:?}");
    }

    #[tokio::test]
    async fn a_wallet_below_the_threshold_is_not_eligible() {
        let w = world(true).await;
        w.tips(&w.fan, 2).await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("2 of 3");
        assert!(matches!(err, ApiError::NotEligible(_)), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty(), "ACTA is never asked");
        assert_eq!(w.credential().await, None);

        // The creator lowers the threshold: now it is.
        w.set_threshold(2).await;
        w.answer_good(&w.fan.address);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    #[tokio::test]
    async fn claim_sponsors_the_vault_issues_and_is_idempotent() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);

        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        let credential = view.credential.expect("credential");
        assert_eq!(credential.status, CredentialStatus::Issued);
        assert_eq!(credential.vc_id, format!("sup-{}", w.creator.address));
        assert_eq!(credential.vault, w.vault(&w.fan.address));
        assert!(credential.tx_hash.is_some() && credential.issued_at.is_some());
        assert_eq!((view.tips, view.threshold, view.eligible), (3, 3, true));

        // Both transactions were signed by the issuer and sent through our RPC.
        let envelopes = w.chain().envelopes.lock().expect("lock").clone();
        assert_eq!(envelopes.len(), 2);
        let id = network_id(TESTNET_PASSPHRASE);
        for envelope in &envelopes {
            assert!(crate::stellar_tx::signed_by(envelope, w.issuer.address(), id));
            let (_, max) = crate::stellar_tx::time_bounds(envelope).expect("bounds");
            assert!(i64::try_from(max).expect("i64") <= now() + ISSUER_TX_TTL_SECS, "short expiry");
        }
        assert_eq!(credential.tx_hash.as_deref(), Some(hex(&w.chain().sent.lock().expect("lock")[1]).as_str()));

        // The body ACTA got: our credential, with no personal data.
        let requests = w.acta().requests.lock().expect("lock").clone();
        let issue = &requests.iter().find(|(p, _)| p == ISSUE).expect("issue").1;
        let data: serde_json::Value = serde_json::from_str(issue["vcData"].as_str().expect("vcData")).expect("json");
        assert_eq!(data["credentialSubject"]["minTips"], 3);
        assert_eq!(data["credentialSubject"]["handle"], "ana");
        assert_eq!(issue["issuer"], w.issuer.address());

        // Again: same credential, nothing new asked or sent.
        let again = w.service.claim("ana", &w.fan.address, now()).await.expect("again");
        assert_eq!(again.credential.expect("credential").tx_hash, credential.tx_hash);
        assert_eq!(w.acta().requests.lock().expect("lock").len(), 2);
        assert_eq!(w.chain().sent_count(), 2);
    }

    #[tokio::test]
    async fn an_existing_vault_or_credential_is_not_created_again() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.chain().sent_count(), 1, "only the issue");

        // A fresh database (the vault already holds our credential).
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        w.acta().answer(ISSUE, vec![Err((409, "vc_already_exists".into()))]);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        let credential = view.credential.expect("credential");
        assert_eq!((credential.status, credential.tx_hash), (CredentialStatus::Issued, None));
        assert_eq!(w.chain().sent_count(), 0);
    }

    #[tokio::test]
    async fn a_transaction_that_fails_the_check_is_never_signed() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        let vc = vc_id(&w.creator.address);
        let bad = [
            w.issue_xdr(&w.fan.address, &vc, verify::MAX_ISSUANCE_FEE_STROOPS + 1),
            w.issue_xdr(&w.fan.address, "sup-someone-else", 1),
        ];
        for xdr in bad {
            w.acta().answer(ISSUE, vec![Ok(json!({ "xdr": xdr }))]);
            let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("refused");
            // A fixed text: what differed (addresses, amounts) stays in the log.
            assert!(matches!(err, ApiError::Acta(ref m) if m == "refused to sign the issue transaction it returned"), "{err:?}");
            assert_eq!(w.credential().await.expect("row").status, CredentialStatus::Failed);
        }
        // Only the vault deploys went out, never an issue.
        let sent = w.chain().envelopes.lock().expect("lock").clone();
        assert!(sent.iter().all(|e| invocation(e).expect("call").call.function_name.0.as_slice() == b"deploy_sponsored"));

        // A deploy for another owner is refused too.
        let w2 = world(true).await;
        w2.tips(&w2.fan, 3).await;
        w2.answer_good(&w2.fan.address);
        w2.acta().answer(DEPLOY, vec![Ok(json!({ "xdr": w2.deploy_xdr(&w2.creator.address) }))]);
        let err = w2.service.claim("ana", &w2.fan.address, now()).await.expect_err("refused");
        assert!(matches!(err, ApiError::Acta(_)), "{err:?}");
        assert_eq!(w2.chain().sent_count(), 0);

        // A failed claim is retried by the next one.
        w.answer_good(&w.fan.address);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("retry");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    #[tokio::test]
    async fn acta_errors_are_ours_and_mark_the_attempt_failed() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.acta().answer(DEPLOY, vec![Err((400, "bad_request".into()))]);
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("acta");
        let ApiError::Acta(message) = &err else { panic!("{err:?}") };
        assert!(!message.contains("scripted error"), "ACTA's text stays in the log: {message}");
        assert_eq!(w.credential().await.expect("row").status, CredentialStatus::Failed);
    }

    #[tokio::test]
    async fn an_unconfirmed_issue_stays_pending_and_the_next_claim_finishes_it() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;

        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("unconfirmed");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        let pending = w.credential().await.expect("row");
        assert_eq!(pending.status, CredentialStatus::Pending);
        let stored = pending.tx.expect("signed issue stored before it was sent");

        // While it is unseen, a read leaves it pending.
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Pending);

        // It lands: the next claim sends the same transaction, not a new one.
        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        let credential = view.credential.expect("credential");
        assert_eq!(credential.status, CredentialStatus::Issued);
        assert_eq!(credential.tx_hash.as_deref(), Some(stored.hash.as_str()));
        assert_eq!(w.acta().calls(ISSUE), 1, "never a second issue");
    }

    #[tokio::test]
    async fn an_issue_the_rpc_refuses_stays_pending_and_is_sent_again() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        *w.chain().refuse_send.lock().expect("lock") = Some(SendError::Unknown("connection reset".into()));
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("refused");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        let stored = w.credential().await.expect("row").tx.expect("stored");

        *w.chain().refuse_send.lock().expect("lock") = None;
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        assert_eq!(view.credential.expect("credential").tx_hash, Some(stored.hash));
        assert_eq!(w.acta().calls(ISSUE), 1);
    }

    #[tokio::test]
    async fn a_read_settles_a_pending_issue_that_landed() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;
        w.service.claim("ana", &w.fan.address, now()).await.expect_err("unconfirmed");

        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.chain().sent_count(), 1, "a read never sends");
    }

    #[tokio::test]
    async fn a_failed_or_expired_issue_is_replaced_by_a_new_attempt() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        // Each attempt gets a transaction of its own, as ACTA builds them
        // with the issuer's sequence number at the time.
        let vc = vc_id(&w.creator.address);
        let issues = (8..11).map(|seq| Ok(json!({ "xdr": w.issue_xdr_at(&w.fan.address, &vc, 1, seq) }))).collect();
        w.acta().answer(ISSUE, issues);
        *w.chain().outcome.lock().expect("lock") = Outcome::Fails;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("failed");
        assert!(matches!(err, ApiError::TransactionFailed(_)), "{err:?}");
        assert_eq!(w.credential().await.expect("row").status, CredentialStatus::Failed);

        // An attempt left pending long past its expiry is dropped too.
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;
        w.service.claim("ana", &w.fan.address, now()).await.expect_err("unconfirmed");
        let stored = w.credential().await.expect("row").tx.expect("stored");
        w.chain().never_lands.lock().expect("lock").push(hash_from_hex(&stored.hash).expect("hash"));
        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let later = now() + ISSUER_TX_TTL_SECS + LANDING_GRACE_SECS + 1;
        let view = w.service.claim("ana", &w.fan.address, later).await.expect("new attempt");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(ISSUE), 3);
    }

    #[tokio::test]
    async fn exclusive_content_needs_a_signed_message_and_a_credential() {
        let w = world(true).await;
        w.set_threshold(3).await;
        w.tips(&w.fan, 3).await;
        let ts = now();

        // No credential yet.
        let err = w.service.exclusive("ana", &w.access(&w.fan, MessageScheme::Sep53, ts), now()).await.expect_err("none");
        assert!(matches!(err, ApiError::NoCredential), "{err:?}");

        w.answer_good(&w.fan.address);
        w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        let expected = ExclusiveView {
            text: Some("Gracias por el apoyo".into()),
            url: Some("https://x.example/vip".into()),
        };
        for scheme in [MessageScheme::Sep53, MessageScheme::Cavos] {
            let content = w.service.exclusive("ana", &w.access(&w.fan, scheme, ts), now()).await.expect("content");
            assert_eq!(content, expected, "{scheme:?}");
        }

        // A signature under the other scheme, by another wallet, or for
        // another message.
        let mut wrong_scheme = w.access(&w.fan, MessageScheme::Sep53, ts);
        wrong_scheme.scheme = MessageScheme::Cavos;
        let mut other_signer = w.access(&Wallet::new(9), MessageScheme::Sep53, ts);
        other_signer.wallet = w.fan.address.clone();
        let mut other_ts = w.access(&w.fan, MessageScheme::Sep53, ts);
        other_ts.ts = ts - 1;
        let mut garbage = w.access(&w.fan, MessageScheme::Sep53, ts);
        garbage.signature = "nope".into();
        for request in [wrong_scheme, other_signer, other_ts, garbage] {
            let err = w.service.exclusive("ana", &request, now()).await.expect_err("bad signature");
            assert!(matches!(err, ApiError::InvalidSignature), "{err:?}");
        }
        let stale = w.access(&w.fan, MessageScheme::Sep53, ts - 600);
        let err = w.service.exclusive("ana", &stale, now()).await.expect_err("stale");
        assert!(matches!(err, ApiError::StaleSignature(_)), "{err:?}");
    }

    #[tokio::test]
    async fn the_owner_always_reads_their_own_content() {
        // Rewards off, no credential, no tips: still the owner's.
        let w = world(false).await;
        w.set_threshold(5).await;
        let content = w.service.exclusive("ana", &w.access(&w.creator, MessageScheme::Sep53, now()), now()).await.expect("owner");
        assert_eq!(content.text.as_deref(), Some("Gracias por el apoyo"));
        // Nothing saved: empty, not an error.
        let w = world(false).await;
        let content = w.service.exclusive("ana", &w.access(&w.creator, MessageScheme::Cavos, now()), now()).await.expect("owner");
        assert_eq!(content, ExclusiveView { text: None, url: None });
    }

    #[tokio::test]
    async fn a_revocation_in_the_vault_is_honored_and_cached() {
        let w = world(true).await;
        w.set_threshold(3).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        w.acta().answer(VERIFY, vec![Ok(json!({ "status": "valid" })), Ok(json!({ "status": "revoked" }))]);

        // Just issued: checked at issuance, the vault is not asked.
        let request = w.access(&w.fan, MessageScheme::Sep53, now());
        w.service.exclusive("ana", &request, now()).await.expect("content");
        assert_eq!(w.acta().calls(VERIFY), 0);

        // After the cache window: valid, then revoked.
        let later = now() + REVOCATION_CHECK_SECS;
        let request = w.access(&w.fan, MessageScheme::Sep53, now());
        w.service.exclusive("ana", &request, later).await.expect("still valid");
        assert_eq!(w.acta().calls(VERIFY), 1);
        let much_later = later + REVOCATION_CHECK_SECS;
        let err = w.service.exclusive("ana", &w.access(&w.fan, MessageScheme::Sep53, much_later), much_later).await.expect_err("revoked");
        assert!(matches!(err, ApiError::NoCredential), "{err:?}");
        assert_eq!(w.acta().calls(VERIFY), 2);
        // The read shows what the exclusive request learned.
        let view = w.service.standing("ana", Some(&w.fan.address), much_later).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Revoked);

        // A revoked credential is not issued again.
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Revoked);
        assert_eq!(w.acta().calls(ISSUE), 1);
    }

    // ------------------------------------------------- review fixes (A1, M1-M3)

    /// A1: a tip under the creator's price does not count, in the read and
    /// in the claim (one stroop per tip used to be enough).
    #[tokio::test]
    async fn only_tips_of_at_least_one_coffee_count() {
        let w = world(true).await;
        w.tips_of(&w.fan, 3, 1).await;
        w.tips_of(&w.fan, 1, PRICE - 1).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.threshold, view.tips, view.eligible), (3, 0, false));
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("dust tips");
        assert!(matches!(err, ApiError::NotEligible(_)), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty(), "ACTA is never asked");

        // A tip of exactly one coffee, or more, counts.
        w.tips_of(&w.fan, 2, PRICE).await;
        w.tips_of(&w.fan, 1, PRICE * 5).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.tips, view.eligible), (3, true));
        w.answer_good(&w.fan.address);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    /// A1: past the daily cap of attempts for the creator, or in all, a new
    /// claim is a 503 and nothing is asked or sent.
    #[tokio::test]
    async fn new_attempts_stop_at_the_daily_caps() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.attempts(&w.creator.address, MAX_ATTEMPTS_PER_CREATOR_PER_DAY, now() - 60).await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("creator cap");
        assert!(matches!(err, ApiError::RewardsPaused), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());
        assert_eq!(w.credential().await, None);

        // Attempts older than a day no longer count.
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.attempts(&w.creator.address, MAX_ATTEMPTS_PER_CREATOR_PER_DAY, now() - DAY_SECS - 60).await;
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("old attempts");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);

        // The global cap counts every creator.
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        let other = Wallet::new(7);
        let mut conn = w.pool.acquire().await.expect("connection");
        let bo = NewCreator {
            owner: other.address.clone(),
            handle: "bo".into(),
            price: PRICE,
            event_id: "0000000000000000002-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        creators_repo::insert(&mut conn, &bo).await.expect("creator");
        drop(conn);
        w.attempts(&other.address, MAX_ATTEMPTS_PER_DAY, now() - 60).await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("global cap");
        assert!(matches!(err, ApiError::RewardsPaused), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());
    }

    /// A1: under the XLM floor (or when the balance cannot be read) the
    /// issuer starts nothing.
    #[tokio::test]
    async fn the_issuer_starts_nothing_under_its_xlm_floor() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        *w.chain().balance.lock().expect("lock") = Ok(ISSUER_MIN_BALANCE_STROOPS - 1);
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("floor");
        assert!(matches!(err, ApiError::RewardsPaused), "{err:?}");
        *w.chain().balance.lock().expect("lock") = Err("rpc down".into());
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("unreadable");
        assert!(matches!(err, ApiError::Chain(ref m) if !m.contains("rpc down")), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());
        assert_eq!((w.chain().sent_count(), w.credential().await), (0, None));

        *w.chain().balance.lock().expect("lock") = Ok(ISSUER_MIN_BALANCE_STROOPS);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("at the floor");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    /// M1: the public read never asks ACTA, even for an issued credential
    /// past its revocation cache (verify-vc counts against the write quota).
    #[tokio::test]
    async fn a_read_never_asks_acta() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.service.claim("ana", &w.fan.address, now()).await.expect("claim");
        w.acta().answer(VERIFY, vec![Ok(json!({ "status": "revoked" }))]);
        let later = now() + 10 * REVOCATION_CHECK_SECS;
        let view = w.service.standing("ana", Some(&w.fan.address), later).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(VERIFY), 0);
    }

    /// M2: a claim that cannot get the issuing lock in time answers
    /// `rate_limited` (the page lets the visitor retry) instead of hanging.
    #[tokio::test]
    async fn a_claim_behind_a_busy_lock_is_told_to_retry() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        let held = w.service.lock.lock().await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("busy");
        assert!(matches!(err, ApiError::RateLimited { retry_after_secs } if retry_after_secs > 0), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());
        drop(held);
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("its turn");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    /// An issue the network refuses for good (`txBadSeq`...) is failed at
    /// once, and the next claim builds a new one.
    #[tokio::test]
    async fn an_issue_the_network_rejects_fails_and_the_next_claim_builds_a_new_one() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        let vc = vc_id(&w.creator.address);
        let issues = (8..10).map(|seq| Ok(json!({ "xdr": w.issue_xdr_at(&w.fan.address, &vc, 1, seq) }))).collect();
        w.acta().answer(ISSUE, issues);
        *w.chain().refuse_send.lock().expect("lock") = Some(SendError::Rejected("TxBadSeq".into()));
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("rejected");
        assert!(matches!(err, ApiError::TransactionFailed(_)), "{err:?}");
        let failed = w.credential().await.expect("row");
        assert_eq!((failed.status, failed.tx), (CredentialStatus::Failed, None));

        *w.chain().refuse_send.lock().expect("lock") = None;
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("new attempt");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(ISSUE), 2);
    }

    /// The stored expiry is the envelope's own maxTime, even when ACTA set
    /// one earlier than ours.
    #[tokio::test]
    async fn the_stored_expiry_is_the_envelopes_max_time() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        let soon = u64::try_from(now() + 60).expect("u64");
        let vc = vc_id(&w.creator.address);
        let mut envelope = decode_envelope(&w.issue_xdr(&w.fan.address, &vc, 1)).expect("xdr");
        cap_max_time(&mut envelope, soon).expect("cap");
        w.acta().answer(ISSUE, vec![Ok(json!({ "xdr": encode_envelope(&envelope).expect("xdr") }))]);
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;
        w.service.claim("ana", &w.fan.address, now()).await.expect_err("unconfirmed");
        let stored = w.credential().await.expect("row").tx.expect("stored");
        assert_eq!(stored.expires_at, i64::try_from(soon).expect("i64"));
    }

    // ------------------------------------------- re-review fixes (H1, M1, M2)

    /// Leaves the fan's credential pending with its signed issue, unseen.
    async fn pending_issue(w: &World) -> StoredTx {
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("unconfirmed");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        let pending = w.credential().await.expect("row");
        assert_eq!(pending.status, CredentialStatus::Pending);
        pending.tx.expect("stored")
    }

    /// H1: a pending credential whose issue failed on-chain turns `failed` on
    /// a read (it used to stay pending until someone claimed again), so the
    /// page offers the claim again.
    #[tokio::test]
    async fn a_read_fails_a_pending_issue_that_failed_on_chain() {
        let w = world(true).await;
        pending_issue(&w).await;
        *w.chain().outcome.lock().expect("lock") = Outcome::Fails;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("read");
        let credential = view.credential.expect("credential");
        assert_eq!((credential.status, credential.tx_hash), (CredentialStatus::Failed, None));
        assert_eq!(w.chain().sent_count(), 1, "a read never sends");
    }

    /// H1: an issue the RPC never shows stays pending through its expiry and
    /// the landing grace, then a read fails it and a new claim builds another.
    #[tokio::test]
    async fn a_read_fails_a_pending_issue_that_expired_unseen() {
        let w = world(true).await;
        let stored = pending_issue(&w).await;
        w.chain().never_lands.lock().expect("lock").push(hash_from_hex(&stored.hash).expect("hash"));
        let at_grace = stored.expires_at + LANDING_GRACE_SECS;
        let view = w.service.standing("ana", Some(&w.fan.address), at_grace).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Pending, "it may still show up");

        let view = w.service.standing("ana", Some(&w.fan.address), at_grace + 1).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Failed);

        let vc = vc_id(&w.creator.address);
        w.acta().answer(ISSUE, vec![Ok(json!({ "xdr": w.issue_xdr_at(&w.fan.address, &vc, 1, 9) }))]);
        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let view = w.service.claim("ana", &w.fan.address, at_grace + 1).await.expect("new attempt");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(ISSUE), 2);
    }

    /// H1: a pending credential with no signed issue (its claim was dropped
    /// midway) turns `failed` on a read once it has not moved for
    /// [`STALE_PENDING_SECS`]; before that it is left alone.
    #[tokio::test]
    async fn a_read_fails_a_pending_attempt_abandoned_before_signing() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        let repo = SqliteCredentialRepository::new(w.pool.clone());
        let started = now() - STALE_PENDING_SECS;
        let vault = w.vault(&w.fan.address);
        assert!(repo.start_attempt(&w.creator.address, &w.fan.address, &vc_id(&w.creator.address), &vault, started).await.expect("start"));

        let view = w.service.standing("ana", Some(&w.fan.address), started + STALE_PENDING_SECS).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Pending);
        let view = w.service.standing("ana", Some(&w.fan.address), started + STALE_PENDING_SECS + 1).await.expect("read");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Failed);
        assert_eq!(w.chain().sent_count(), 0);
    }

    /// M1: whatever the creator's price, a tip counts only from 1 USDC: a
    /// creator with a tiny price cannot farm credentials with dust tips to
    /// their own wallets.
    #[tokio::test]
    async fn tips_under_one_usdc_never_count() {
        let w = world_priced(true, 1_000_000).await;
        w.tips_of(&w.fan, 3, MIN_COUNTED_TIP - 1).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.tips, view.eligible), (0, false));
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("under 1 USDC");
        assert!(matches!(err, ApiError::NotEligible(_)), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());

        w.tips_of(&w.fan, 3, MIN_COUNTED_TIP).await;
        let view = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("standing");
        assert_eq!((view.tips, view.eligible), (3, true));
    }

    /// M1: a creator gets at most 15 attempts a day (it was 50), and over a
    /// cap the claim says `rewards_paused`, not `rewards_unavailable`.
    #[tokio::test]
    async fn a_creator_gets_fifteen_attempts_a_day() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.attempts(&w.creator.address, 15, now() - 60).await;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("creator cap");
        assert!(matches!(err, ApiError::RewardsPaused), "{err:?}");
        assert!(w.acta().requests.lock().expect("lock").is_empty());

        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.attempts(&w.creator.address, 14, now() - 60).await;
        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("under the cap");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    /// M2: a row is held by one claim at a time; a refused try leaves the
    /// holder's row held, and dropping the guard frees it.
    #[test]
    fn a_row_has_one_holder() {
        let rows = BusyRows::default();
        let held = rows.try_take("GCREATOR", "GFAN").expect("free");
        assert!(rows.try_take("GCREATOR", "GFAN").is_none());
        assert!(rows.try_take("GCREATOR", "GFAN").is_none(), "a refused try does not free the row");
        let other = rows.try_take("GCREATOR", "GOTHER").expect("another row");
        drop(held);
        assert!(rows.try_take("GCREATOR", "GFAN").is_some());
        drop(other);
    }

    /// M2: once the issue is sent, the issuing lock is free while it
    /// confirms; another claim of the same wallet gets the pending credential
    /// (no second issue), and a read leaves the row to the claim.
    #[tokio::test]
    async fn the_issuing_lock_is_free_while_an_issue_confirms() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        let gate = Arc::new(Semaphore::new(0));
        *w.chain().status_gate.lock().expect("lock") = Some(gate.clone());

        let first = w.service.claim("ana", &w.fan.address, now());
        let meanwhile = async {
            w.chain().status_waiting.notified().await;
            assert!(w.service.lock.try_lock().is_ok(), "the issuing lock is held while confirming");
            let again = w.service.claim("ana", &w.fan.address, now()).await.expect("same wallet");
            let pending = again.credential.expect("credential");
            assert_eq!(pending.status, CredentialStatus::Pending);
            assert!(pending.tx_hash.is_some());
            let read = w.service.standing("ana", Some(&w.fan.address), now()).await.expect("read");
            assert_eq!(read.credential.expect("credential").status, CredentialStatus::Pending);
            gate.add_permits(100);
        };
        // Bounded: a row freed by mistake lets the read wait on the gate forever.
        let (claimed, ()) = tokio::time::timeout(Duration::from_secs(10), async { tokio::join!(first, meanwhile) })
            .await
            .expect("the claim and the reads finish");
        assert_eq!(claimed.expect("claim").credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!((w.acta().calls(ISSUE), w.chain().sent_count()), (1, 1), "one issue, sent once");
    }

    /// M2: with the lock released before the confirmation, a claim of another
    /// wallet waits for the issue sent last (its sequence number): unseen, it
    /// is told to retry and nothing new is built; once it lands, it goes on.
    #[tokio::test]
    async fn a_new_attempt_waits_for_the_issue_sent_last() {
        let w = world(true).await;
        pending_issue(&w).await;
        let other = Wallet::new(8);
        w.tips(&other, 3).await;
        w.answer_good(&other.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);

        let err = w.service.claim("ana", &other.address, now()).await.expect_err("busy issuer");
        assert!(matches!(err, ApiError::RateLimited { .. }), "{err:?}");
        assert_eq!(w.acta().calls(DEPLOY), 1, "nothing built for the other wallet");

        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let view = w.service.claim("ana", &other.address, now()).await.expect("its turn");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(ISSUE), 2);
    }

    // ------------------------------------------ re-review fixes (round 3, lows)

    /// A vault deploy sent but not confirmed holds the issuer's sequence
    /// number like an issue does: a claim of another wallet is told to retry
    /// and builds nothing until it lands.
    #[tokio::test]
    async fn a_new_attempt_waits_for_an_unconfirmed_vault_deploy() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        *w.chain().outcome.lock().expect("lock") = Outcome::Unseen;
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("deploy unconfirmed");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        assert_eq!((w.acta().calls(DEPLOY), w.acta().calls(ISSUE), w.chain().sent_count()), (1, 0, 1));

        let other = Wallet::new(8);
        w.tips(&other, 3).await;
        w.answer_good(&other.address);
        let err = w.service.claim("ana", &other.address, now()).await.expect_err("busy issuer");
        assert!(matches!(err, ApiError::RateLimited { .. }), "{err:?}");
        assert_eq!(w.acta().calls(DEPLOY), 1, "nothing built for the other wallet");

        *w.chain().outcome.lock().expect("lock") = Outcome::Lands;
        let view = w.service.claim("ana", &other.address, now()).await.expect("its turn");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
    }

    /// `TRY_AGAIN_LATER` means the RPC queued nothing: the issue holds no
    /// sequence number (another wallet's claim does not wait for it), and the
    /// row stays pending with it, so the next claim sends the same one again.
    #[tokio::test]
    async fn an_issue_the_rpc_did_not_queue_does_not_hold_the_issuer() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        w.acta().answer(DEPLOY, vec![Err((409, "vault_already_exists".into()))]);
        *w.chain().refuse_send.lock().expect("lock") = Some(SendError::NotTaken("TRY_AGAIN_LATER".into()));
        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("not queued");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        let stored = w.credential().await.expect("row").tx.expect("stored");
        assert!(w.service.last_sent.lock().expect("lock").is_none(), "nothing in flight");
        *w.chain().refuse_send.lock().expect("lock") = None;

        let other = Wallet::new(8);
        w.tips(&other, 3).await;
        let vc = vc_id(&w.creator.address);
        w.acta().answer(ISSUE, vec![Ok(json!({ "xdr": w.issue_xdr_at(&other.address, &vc, 1, 9) }))]);
        let view = w.service.claim("ana", &other.address, now()).await.expect("not waiting on the fan's issue");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);

        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("sent again");
        let credential = view.credential.expect("credential");
        assert_eq!((credential.status, credential.tx_hash), (CredentialStatus::Issued, Some(stored.hash)));
        assert_eq!(w.acta().calls(ISSUE), 2, "the fan's issue was never built again");
    }

    /// A claim whose row another claim holds never answers with the row's
    /// `failed` from an earlier attempt (two tabs: the page showed an error
    /// while the first claim was still working): it is told to retry until
    /// the row has a sent issue or a final credential.
    #[tokio::test]
    async fn a_claim_on_a_busy_row_retries_unless_there_is_something_to_show() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        let repo = SqliteCredentialRepository::new(w.pool.clone());
        let (creator, fan) = (w.creator.address.as_str(), w.fan.address.as_str());
        let (vc, vault) = (vc_id(creator), w.vault(fan));
        assert!(repo.start_attempt(creator, fan, &vc, &vault, now()).await.expect("start"));
        let held = w.service.rows.try_take(creator, fan).expect("free row");

        let err = w.service.claim("ana", fan, now()).await.expect_err("building");
        assert!(matches!(err, ApiError::RateLimited { .. }), "pending without an issue: {err:?}");
        repo.mark_failed(creator, fan, "earlier attempt", now()).await.expect("fail");
        let err = w.service.claim("ana", fan, now()).await.expect_err("retrying");
        assert!(matches!(err, ApiError::RateLimited { .. }), "failed from an earlier attempt: {err:?}");

        assert!(repo.start_attempt(creator, fan, &vc, &vault, now()).await.expect("start again"));
        repo.mark_issued(creator, fan, now()).await.expect("issued");
        let view = w.service.claim("ana", fan, now()).await.expect("final credential");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert!(w.acta().requests.lock().expect("lock").is_empty(), "nothing built while the row is held");
        drop(held);
    }

    /// Regression test: ACTA's `/sponsored-vault/create` returns `400 bad_request`
    /// on testnet when the vault already exists on-chain. Checking the vault's
    /// contract instance via our RPC skips the deploy call altogether.
    #[tokio::test]
    async fn skips_vault_deploy_when_vault_already_exists_on_chain() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        // Simulate live ACTA behavior if `/sponsored-vault/create` were called.
        w.acta().answer(DEPLOY, vec![Err((400, "bad_request".into()))]);
        w.chain().existing_vaults.lock().expect("lock").insert(w.vault(&w.fan.address));

        let view = w.service.claim("ana", &w.fan.address, now()).await.expect("issued without deploy");
        assert_eq!(view.credential.expect("credential").status, CredentialStatus::Issued);
        assert_eq!(w.acta().calls(DEPLOY), 0, "existing vault skipped ACTA deploy");
        assert_eq!(w.acta().calls(ISSUE), 1);
    }

    #[tokio::test]
    async fn vault_exists_rpc_error_fails_attempt_without_calling_acta() {
        let w = world(true).await;
        w.tips(&w.fan, 3).await;
        w.answer_good(&w.fan.address);
        *w.chain().vault_exists_error.lock().expect("lock") = Some("rpc down".into());

        let err = w.service.claim("ana", &w.fan.address, now()).await.expect_err("rpc error");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");
        assert_eq!(w.credential().await.expect("row").status, CredentialStatus::Failed);
        assert_eq!(w.acta().calls(DEPLOY), 0);
        assert_eq!(w.acta().calls(ISSUE), 0);
    }
}
