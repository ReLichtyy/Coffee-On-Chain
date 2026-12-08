//! Goal use cases (docs/decisiones/0011).
//!
//! - The creator creates the goal and marks it completed; a contributor
//!   funds it. For each, the backend asks Trustless Work for the transaction,
//!   checks it, and returns it unsigned; the person's wallet signs it in the
//!   browser and sends it back to [`GoalService::submit`].
//! - The platform approves and releases a completed goal, and disputes and
//!   refunds an expired one. Those transactions are signed here with the
//!   platform keys, right after completion and on every worker tick, and only
//!   after [`verify::check_platform_tx`] pinned them to that exact step.
//! - Every transaction is confirmed on the Stellar RPC before the database
//!   records its effect, and the database only records what landed. Each
//!   platform step first reads the escrow on-chain and skips what is already
//!   done there, and every platform transaction is stored before it is sent,
//!   so a retry finds it instead of building another.
//!
//! Everything that sends a transaction or changes a goal's state runs under
//! one lock: the backend is a single machine (docs/decisiones/0009), and this
//! keeps two requests (or a request and the worker) from racing on a goal.

use std::time::Duration;

use tokio::sync::Mutex;

use super::chain::{Chain, TxStatus};
use super::escrow::{mismatches, EscrowOnChain, ExpectedEscrow};
use super::model::{
    parse_amount, refund_plan, CompleteRequest, ContributeRequest, Contribution, Goal, GoalStatus, GoalView, NewGoal,
    NewGoalRequest, PendingTx, PreparedTx, Raised, RefundPlanError, Step, StepTx, SubmitRequest, TxKind,
    MAX_CONTRIBUTORS, USDC_CODE, USDC_UNIT,
};
use super::repository::{Applied, GoalRepository};
use super::trustless::{self as tw, EscrowSpec, TwApi, TwError};
use super::verify::{self, DeployCheck, PlatformCall};
use crate::clock::unix_now;
use crate::error::{ApiError, RepoError};
use crate::modules::creators::repository::CreatorRepository;
use crate::stellar::{account_public_key, canonical_address};
use crate::stellar_tx::{
    asset_contract, cap_max_time, decode_envelope, deployed_contract, encode_envelope, hash_from_hex, hex, network_id,
    same_transaction, signature_count, signed_by, source_account, time_bounds, tx_hash, PlatformKey,
};
use stellar_xdr::{ScVal, TransactionEnvelope};

/// Evidence sent to the escrow when the creator attaches none (the API
/// requires the field).
const DEFAULT_EVIDENCE: &str = "completed";
/// Window in which prepared drafts and transactions count against the limits
/// below (and in which an identical draft is handed out again).
const OPEN_WINDOW_SECS: i64 = 15 * 60;
/// Goals a creator may have waiting for the deploy signature in that window.
const MAX_RECENT_DRAFTS: usize = 5;
/// Unapplied fund or complete transactions per wallet and goal in that window.
const MAX_OPEN_PENDING: usize = 5;
/// Drafts with no transaction left (the worker forgot their deploy once it
/// could no longer land) are deleted once they are this old.
pub const STALE_DRAFT_SECS: i64 = 60 * 60;
/// Wallet transactions (deploy, fund, complete) expire this long after they
/// are prepared, and fund and complete before the goal's deadline too. Short,
/// so a signed transaction that never came back is known dead soon: the
/// frontend drops one only after its latest time plus [`LANDING_GRACE_SECS`].
pub const WALLET_TX_TTL_SECS: i64 = 10 * 60;
/// A prepared deploy is handed out again only while it has at least this
/// long left to be signed and sent.
const MIN_REUSE_LEFT_SECS: i64 = 2 * 60;
/// Wait after the first failure of a platform step; doubles with each
/// failure in a row, up to [`STEP_RETRY_MAX_SECS`].
const STEP_RETRY_MIN_SECS: i64 = 20;
const STEP_RETRY_MAX_SECS: i64 = 10 * 60;
/// The worker expires a goal this long after its deadline, so a contribution
/// that landed in the last ledger before it is on the RPC by then.
pub const EXPIRY_GRACE_SECS: i64 = 30;
/// A prepared transaction the RPC does not know is forgotten this long after
/// its latest valid time: it can no longer land, and the RPC has had time to
/// show it if it landed in the last ledger.
const LANDING_GRACE_SECS: i64 = 2 * 60;
/// Platform transactions expire this long after they are signed, so an
/// attempt that did not land is known to be dead soon after.
const PLATFORM_TX_TTL_SECS: i64 = 5 * 60;

/// What the backend needs to act on goals: Trustless Work, the RPC and the
/// platform keys. `None` in the service when goals are off.
pub struct Runtime<T, X> {
    pub tw: T,
    pub chain: X,
    /// Approver, release signer and platform address.
    pub platform: PlatformKey,
    pub dispute_resolver: PlatformKey,
    pub network_passphrase: String,
    pub usdc_issuer: String,
    /// USDC's token contract (`C...`) on this network, derived from the issuer.
    pub usdc_token: String,
    /// Trustless Work's 0.3 % fee account on this network, if known.
    tw_fee_address: Option<&'static str>,
    network_id: [u8; 32],
}

impl<T, X> Runtime<T, X> {
    /// Fails when `usdc_issuer` is not a valid issuer.
    pub fn new(
        tw: T,
        chain: X,
        platform: PlatformKey,
        dispute_resolver: PlatformKey,
        network_passphrase: String,
        usdc_issuer: String,
    ) -> Result<Self, String> {
        let network_id = network_id(&network_passphrase);
        let usdc_token = asset_contract(USDC_CODE, &usdc_issuer, network_id)
            .ok_or_else(|| format!("USDC_ISSUER {usdc_issuer:?} is not a valid asset issuer"))?;
        let tw_fee_address = verify::trustless_work_fee_address(&network_passphrase);
        Ok(Self {
            tw,
            chain,
            platform,
            dispute_resolver,
            network_passphrase,
            usdc_issuer,
            usdc_token,
            tw_fee_address,
            network_id,
        })
    }

    /// The escrow a goal asks for, as checked before and after its deploy.
    fn expected_escrow<'a>(&'a self, engagement_id: Option<&'a str>, creator: &'a str, target: i128) -> ExpectedEscrow<'a> {
        ExpectedEscrow {
            engagement_id,
            creator,
            platform: self.platform.address(),
            dispute_resolver: self.dispute_resolver.address(),
            amount: target,
            trustline: &self.usdc_token,
        }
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

/// A transaction confirmed on-chain.
struct Confirmed {
    return_value: Option<ScVal>,
    /// `contractId` Trustless Work reported when it sent the transaction.
    tw_contract_id: Option<String>,
}

pub struct GoalService<R, C, T, X> {
    goals: R,
    creators: C,
    runtime: Option<Runtime<T, X>>,
    confirmation: Confirmation,
    /// Wall clock read again after waiting for the lock.
    clock: fn() -> i64,
    lock: Mutex<()>,
}

impl<R: GoalRepository, C: CreatorRepository, T: TwApi, X: Chain> GoalService<R, C, T, X> {
    pub fn new(goals: R, creators: C, runtime: Option<Runtime<T, X>>) -> Self {
        Self {
            goals,
            creators,
            runtime,
            confirmation: Confirmation::default(),
            clock: unix_now,
            lock: Mutex::new(()),
        }
    }

    #[cfg(test)]
    pub fn with_confirmation(mut self, confirmation: Confirmation) -> Self {
        self.confirmation = confirmation;
        self
    }

    #[cfg(test)]
    pub fn with_clock(mut self, clock: fn() -> i64) -> Self {
        self.clock = clock;
        self
    }

    pub fn enabled(&self) -> bool {
        self.runtime.is_some()
    }

    fn runtime(&self) -> Result<&Runtime<T, X>, ApiError> {
        self.runtime.as_ref().ok_or(ApiError::GoalsUnavailable)
    }

    /// `at_call` (when the request arrived) or the clock now, whichever is
    /// later: waiting for the lock must not make a deadline look unpassed.
    fn now(&self, at_call: i64) -> i64 {
        at_call.max((self.clock)())
    }

    // ------------------------------------------------------------- reads

    /// The creator's newest goal (any state but draft). Works with goals off.
    pub async fn current(&self, handle: &str) -> Result<GoalView, ApiError> {
        let creator = self.creators.by_handle(handle).await?.ok_or(ApiError::CreatorNotFound)?;
        let goal = self
            .goals
            .latest_for_handle(&creator.handle)
            .await?
            .ok_or(ApiError::GoalNotFound)?;
        self.view(goal).await
    }

    pub async fn by_id(&self, id: i64) -> Result<GoalView, ApiError> {
        let goal = self.visible_goal(id).await?;
        self.view(goal).await
    }

    // ----------------------------------------------------------- prepare

    /// Prepares the escrow deploy of a new goal for the creator to sign.
    pub async fn prepare_goal(&self, handle: &str, request: &NewGoalRequest, now: i64) -> Result<PreparedTx, ApiError> {
        let rt = self.runtime()?;
        let (title, description, target, deadline) = request.validate(now)?;
        let creator = self.creators.by_handle(handle).await?.ok_or(ApiError::CreatorNotFound)?;
        if self.goals.live_for_handle(&creator.handle).await?.is_some() {
            return Err(live_goal_conflict(&creator.handle));
        }
        let goal = NewGoal {
            handle: creator.handle.clone(),
            creator: creator.owner.clone(),
            title,
            description,
            target,
            deadline,
        };
        let recent = self.goals.recent_drafts(&goal.handle, now - OPEN_WINDOW_SECS).await?;
        if let Some(prepared) = self.reuse_draft(rt, &recent, &goal, now).await? {
            return Ok(prepared);
        }
        if recent.len() >= MAX_RECENT_DRAFTS {
            return Err(ApiError::GoalConflict(format!(
                "@{} has {} goals waiting for the creator's signature; sign one or try again in a few minutes",
                goal.handle,
                recent.len()
            )));
        }

        let engagement_id = format!("coffeeonchain-{}-{now}", goal.handle);
        let spec = EscrowSpec {
            signer: &goal.creator,
            engagement_id: &engagement_id,
            title: &goal.title,
            description: &goal.description,
            creator: &goal.creator,
            platform: rt.platform.address(),
            dispute_resolver: rt.dispute_resolver.address(),
            amount: goal.target,
            usdc_issuer: &rt.usdc_issuer,
        };
        let mut envelope = decode_from_tw(&tw::deploy(&rt.tw, &spec).await?)?;
        check_source(&envelope, &goal.creator)?;
        let expected = rt.expected_escrow(Some(&engagement_id), &goal.creator, goal.target);
        match verify::check_deploy_call(&envelope, &goal.creator, &expected).map_err(refused_by_check)? {
            DeployCheck::EscrowChecked => {}
            DeployCheck::EscrowNotDecoded => tracing::warn!(
                handle = %goal.handle,
                "could not decode the escrow inside the deploy; it is checked on-chain once the deploy lands"
            ),
        }
        // Before the hash (the transaction id) is taken.
        set_wallet_expiry(&mut envelope, now, None)?;
        // Stored only once Trustless Work built it: a failed request leaves
        // no draft behind.
        let id = self.goals.insert_draft(&goal, &engagement_id, now).await?;
        self.store_pending(rt, id, TxKind::Deploy, &goal.creator, None, None, &envelope, now)
            .await
    }

    /// The deploy prepared for an identical recent draft, while it has at
    /// least [`MIN_REUSE_LEFT_SECS`] left: a retried request gets the same
    /// transaction, not a new draft.
    async fn reuse_draft(
        &self,
        rt: &Runtime<T, X>,
        recent: &[Goal],
        goal: &NewGoal,
        now: i64,
    ) -> Result<Option<PreparedTx>, ApiError> {
        for draft in recent {
            let same = draft.creator == goal.creator
                && draft.title == goal.title
                && draft.description == goal.description
                && draft.target == goal.target
                && draft.deadline == goal.deadline;
            if !same {
                continue;
            }
            for tx in self.goals.pending_for_goal(draft.id).await? {
                if tx.kind != TxKind::Deploy || tx.applied_at.is_some() {
                    continue;
                }
                let envelope = decode_envelope(&tx.unsigned_xdr)
                    .map_err(|e| RepoError::Corrupt(format!("stored transaction {}: {e}", tx.id)))?;
                if !can_no_longer_land(&envelope, now.saturating_add(MIN_REUSE_LEFT_SECS)) {
                    return Ok(Some(PreparedTx {
                        goal_id: draft.id,
                        transaction_id: tx.id,
                        unsigned_xdr: tx.unsigned_xdr,
                        network_passphrase: rt.network_passphrase.clone(),
                    }));
                }
            }
        }
        Ok(None)
    }

    /// Prepares a contribution of `amount` units from `contributor`.
    pub async fn prepare_contribution(
        &self,
        goal_id: i64,
        request: &ContributeRequest,
        now: i64,
    ) -> Result<PreparedTx, ApiError> {
        let rt = self.runtime()?;
        let contributor = account(&request.contributor)?;
        let amount = parse_amount("amount", &request.amount)?;
        let goal = self.visible_goal(goal_id).await?;
        let contributions = self.goals.contributions(goal.id).await?;
        check_can_fund(&goal, &contributions, &contributor, amount, now)?;
        self.check_open_limit(goal.id, TxKind::Fund, &contributor, now).await?;
        let escrow = escrow_of(&goal)?;

        let mut envelope = decode_from_tw(&tw::fund(&rt.tw, escrow, &contributor, amount).await?)?;
        check_source(&envelope, &contributor)?;
        verify::check_fund_call(&envelope, escrow, &contributor, amount).map_err(refused_by_check)?;
        set_wallet_expiry(&mut envelope, now, Some(&goal))?;
        self.store_pending(rt, goal.id, TxKind::Fund, &contributor, Some(amount), None, &envelope, now)
            .await
    }

    /// Prepares the creator's "milestone completed" transaction.
    pub async fn prepare_completion(
        &self,
        goal_id: i64,
        request: &CompleteRequest,
        now: i64,
    ) -> Result<PreparedTx, ApiError> {
        let rt = self.runtime()?;
        let evidence = request.evidence()?;
        let goal = self.visible_goal(goal_id).await?;
        let contributions = self.goals.contributions(goal.id).await?;
        check_can_complete(&goal, &contributions, now)?;
        self.check_open_limit(goal.id, TxKind::Complete, &goal.creator, now).await?;
        let escrow = escrow_of(&goal)?;

        let unsigned = tw::mark_completed(&rt.tw, escrow, &goal.creator, evidence.as_deref().unwrap_or(DEFAULT_EVIDENCE))
            .await?;
        let mut envelope = decode_from_tw(&unsigned)?;
        check_source(&envelope, &goal.creator)?;
        verify::check_complete_call(&envelope, escrow, &goal.creator).map_err(refused_by_check)?;
        set_wallet_expiry(&mut envelope, now, Some(&goal))?;
        self.store_pending(rt, goal.id, TxKind::Complete, &goal.creator, None, evidence, &envelope, now)
            .await
    }

    /// Refuses a new prepared transaction when `signer` already has too many
    /// waiting for a signature on this goal.
    async fn check_open_limit(&self, goal_id: i64, kind: TxKind, signer: &str, now: i64) -> Result<(), ApiError> {
        let open = self
            .goals
            .count_open_pending(goal_id, kind, signer, now - OPEN_WINDOW_SECS)
            .await?;
        if open >= MAX_OPEN_PENDING {
            return Err(ApiError::GoalConflict(format!(
                "{signer} has {open} transactions waiting for a signature on this goal; sign one or try again in a few minutes"
            )));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn store_pending(
        &self,
        rt: &Runtime<T, X>,
        goal_id: i64,
        kind: TxKind,
        signer: &str,
        amount: Option<i128>,
        evidence: Option<String>,
        envelope: &TransactionEnvelope,
        now: i64,
    ) -> Result<PreparedTx, ApiError> {
        let hash = hex(&tx_hash(envelope, rt.network_id).map_err(|e| ApiError::TrustlessWork(e.to_string()))?);
        let unsigned_xdr = encode_envelope(envelope).map_err(|e| ApiError::TrustlessWork(e.to_string()))?;
        // The transaction hash is the id: unique per transaction (it covers
        // the source's sequence number) and what explorers show.
        let pending = PendingTx {
            id: hash.clone(),
            goal_id,
            kind,
            signer: signer.to_string(),
            amount,
            evidence,
            unsigned_xdr: unsigned_xdr.clone(),
            tx_hash: hash.clone(),
            applied_at: None,
            created_at: now,
        };
        if self.goals.pending(&hash).await?.is_none() {
            self.goals.insert_pending(&pending).await?;
        }
        Ok(PreparedTx {
            goal_id,
            transaction_id: hash,
            unsigned_xdr,
            network_passphrase: rt.network_passphrase.clone(),
        })
    }

    // ------------------------------------------------------------ submit

    /// Sends a prepared transaction signed by the wallet, waits for it on
    /// the RPC and records its effect. Sending the same signed XDR again is
    /// safe: an applied transaction just returns the goal. The wallet's
    /// signature is verified here first, so a forged one never reaches
    /// Trustless Work or the lock.
    pub async fn submit(&self, tx_id: &str, request: &SubmitRequest, now: i64) -> Result<GoalView, ApiError> {
        let rt = self.runtime()?;
        let pending = self.goals.pending(tx_id).await?.ok_or(ApiError::TransactionNotFound)?;
        let prepared = decode_envelope(&pending.unsigned_xdr)
            .map_err(|e| RepoError::Corrupt(format!("stored transaction {tx_id}: {e}")))?;
        let signed = decode_envelope(&request.signed_xdr).map_err(|e| ApiError::InvalidTransaction(e.to_string()))?;
        if !same_transaction(&prepared, &signed) {
            return Err(ApiError::InvalidTransaction(
                "the signed XDR is not the transaction prepared for this id".into(),
            ));
        }
        if signature_count(&signed) == 0 {
            return Err(ApiError::InvalidTransaction("the transaction has no signature".into()));
        }
        if !signed_by(&signed, &pending.signer, rt.network_id) {
            return Err(ApiError::InvalidTransaction(format!(
                "the transaction does not carry a valid signature of {}",
                pending.signer
            )));
        }

        let _guard = self.lock.lock().await;
        let now = self.now(now);
        // Read again under the lock: another request may have applied it.
        let pending = self.goals.pending(tx_id).await?.ok_or(ApiError::TransactionNotFound)?;
        let goal_id = pending.goal_id;
        if pending.applied_at.is_none() {
            let goal = self.goals.goal(goal_id).await?.ok_or(ApiError::GoalNotFound)?;
            let hash = tx_hash(&signed, rt.network_id).map_err(|e| ApiError::InvalidTransaction(e.to_string()))?;
            let landed = self.status(rt, hash).await?;
            match landed {
                // Already on-chain (an earlier attempt that lost its
                // response, or the wallet sent it itself): the money moved,
                // so its effect is recorded whatever the goal's state now.
                TxStatus::Success { .. } => {}
                TxStatus::Failed => {
                    return Err(ApiError::TransactionFailed(format!(
                        "transaction {} already failed; prepare a new one",
                        hex(&hash)
                    )))
                }
                TxStatus::NotFound => {
                    self.check_still_valid(&pending, &goal, now).await?;
                    if can_no_longer_land(&signed, now - LANDING_GRACE_SECS) {
                        return Err(ApiError::InvalidTransaction(
                            "this transaction expired before it was sent; prepare a new one".into(),
                        ));
                    }
                    if can_no_longer_land(&signed, now) {
                        // Too late to send, but it may have landed in the
                        // last ledger and the RPC not show it yet: not a
                        // definite "no", so the wallet keeps it and asks again.
                        return Err(ApiError::Chain(format!(
                            "transaction {} expired and is not visible yet; check again in a moment",
                            hex(&hash)
                        )));
                    }
                }
            }
            let confirmed = self.send_and_confirm(rt, &signed, hash, landed).await?;
            self.apply(rt, &pending, &goal, confirmed, now).await?;
            if pending.kind == TxKind::Complete {
                self.process(rt, goal_id, now).await?;
            }
        }
        let goal = self.goals.goal(goal_id).await?.ok_or(ApiError::GoalNotFound)?;
        if goal.status == GoalStatus::Draft {
            // Its deploy was applied without activating it (the escrow did
            // not match, or another live goal won): the goal will never exist.
            return Err(ApiError::GoalNotFound);
        }
        self.view(goal).await
    }

    /// Re-checks, right before sending, what the prepare step checked: time
    /// passed and other transactions may have landed since.
    async fn check_still_valid(&self, pending: &PendingTx, goal: &Goal, now: i64) -> Result<(), ApiError> {
        match pending.kind {
            TxKind::Deploy => {
                if goal.status != GoalStatus::Draft {
                    return Err(ApiError::GoalConflict("this goal was already created".into()));
                }
                if self.goals.live_for_handle(&goal.handle).await?.is_some() {
                    return Err(live_goal_conflict(&goal.handle));
                }
                Ok(())
            }
            TxKind::Fund => {
                let amount = pending
                    .amount
                    .ok_or_else(|| RepoError::Corrupt(format!("fund transaction {} has no amount", pending.id)))?;
                let contributions = self.goals.contributions(goal.id).await?;
                check_can_fund(goal, &contributions, &pending.signer, amount, now)
            }
            TxKind::Complete => {
                let contributions = self.goals.contributions(goal.id).await?;
                check_can_complete(goal, &contributions, now)
            }
        }
    }

    /// Records what a confirmed transaction did. Must hold the lock.
    async fn apply(
        &self,
        rt: &Runtime<T, X>,
        pending: &PendingTx,
        goal: &Goal,
        confirmed: Confirmed,
        now: i64,
    ) -> Result<(), ApiError> {
        match pending.kind {
            TxKind::Deploy => self.apply_deploy(rt, pending, goal, confirmed, now).await,
            TxKind::Fund => {
                let amount = pending
                    .amount
                    .ok_or_else(|| RepoError::Corrupt(format!("fund transaction {} has no amount", pending.id)))?;
                // On-chain means the USDC is in the escrow: always recorded,
                // even over the target or after the deadline, so the release
                // or the refund accounts for it.
                self.goals.record_contribution(pending, amount, now).await?;
                tracing::info!(goal = goal.id, contributor = %pending.signer, amount = %amount, "goal contribution confirmed");
                match goal.status {
                    GoalStatus::Active | GoalStatus::Completed | GoalStatus::Refunding => {}
                    GoalStatus::Expired => {
                        if self
                            .goals
                            .transition(goal.id, GoalStatus::Expired, GoalStatus::Refunding, now)
                            .await?
                            == Applied::Yes
                        {
                            tracing::warn!(goal = goal.id, tx = %pending.tx_hash, "contribution landed after the goal expired; refunding it");
                        }
                    }
                    GoalStatus::Draft | GoalStatus::Released | GoalStatus::Refunded => {
                        tracing::error!(
                            goal = goal.id,
                            status = goal.status.as_str(),
                            tx = %pending.tx_hash,
                            "contribution landed on a goal that is over; the USDC stays in the escrow until a person resolves it"
                        );
                    }
                }
                Ok(())
            }
            TxKind::Complete => match self.goals.complete(pending, now).await? {
                Applied::Yes => {
                    tracing::info!(goal = goal.id, "goal marked completed by the creator");
                    Ok(())
                }
                Applied::StaleState | Applied::LiveGoalExists | Applied::EscrowInUse => {
                    // It landed, so it is applied: never check it again.
                    self.goals.mark_applied(&pending.id, now).await?;
                    tracing::warn!(goal = goal.id, status = goal.status.as_str(), "completion landed on a goal that is no longer active");
                    Ok(())
                }
            },
        }
    }

    /// The escrow is deployed: reads it on-chain and activates the goal only
    /// if it is exactly the escrow the goal asked for.
    async fn apply_deploy(
        &self,
        rt: &Runtime<T, X>,
        pending: &PendingTx,
        goal: &Goal,
        confirmed: Confirmed,
        now: i64,
    ) -> Result<(), ApiError> {
        let escrow = confirmed
            .return_value
            .as_ref()
            .and_then(deployed_contract)
            .or(confirmed.tw_contract_id.filter(|id| is_contract(id)))
            .ok_or_else(|| {
                tracing::error!(goal = goal.id, tx = %pending.tx_hash, "deploy confirmed but its escrow address is unknown");
                ApiError::Chain(format!(
                    "the escrow was deployed (transaction {}) but its address could not be read",
                    pending.tx_hash
                ))
            })?;
        let state = self.escrow_state(rt, &escrow).await?;
        let expected = rt.expected_escrow(goal.engagement_id.as_deref(), &goal.creator, goal.target);
        let problems = mismatches(&state.escrow, &expected);
        if !problems.is_empty() {
            let detail = problems.join("; ");
            tracing::error!(goal = goal.id, %escrow, tx = %pending.tx_hash, problems = %detail, "the deployed escrow is not the goal's; goal not activated");
            self.goals
                .reject_deploy(goal.id, &pending.id, &format!("escrow {escrow} does not match the goal: {detail}"), now)
                .await?;
            return Err(ApiError::TrustlessWork(
                "deployed an escrow that does not match the goal, so the goal was not created".into(),
            ));
        }
        match self.goals.activate(goal.id, &escrow, pending, now).await? {
            Applied::Yes => {
                tracing::info!(goal = goal.id, handle = %goal.handle, %escrow, "goal escrow deployed");
                Ok(())
            }
            Applied::StaleState => Err(ApiError::GoalConflict("this goal was already created".into())),
            // The deploy is on-chain either way: marked applied (with the
            // reason on the draft) so neither a resend nor the worker tries it
            // again.
            Applied::LiveGoalExists => {
                tracing::error!(goal = goal.id, %escrow, "escrow deployed while the creator already had a live goal");
                let error = format!("escrow {escrow} was deployed while @{} had a live goal", goal.handle);
                self.goals.reject_deploy(goal.id, &pending.id, &error, now).await?;
                Err(live_goal_conflict(&goal.handle))
            }
            Applied::EscrowInUse => {
                tracing::error!(goal = goal.id, %escrow, "deploy returned an escrow another goal already uses");
                let error = format!("escrow {escrow} already belongs to another goal");
                self.goals.reject_deploy(goal.id, &pending.id, &error, now).await?;
                Err(ApiError::GoalConflict("this escrow already belongs to another goal".into()))
            }
        }
    }

    // ---------------------------------------------------- platform steps

    /// Worker tick: records wallet transactions that landed without coming
    /// back (and forgets dead ones), deletes drafts left without a deploy,
    /// expires goals past their deadline, and runs the platform steps of
    /// completed and refunding goals whose backoff is over. Failures are
    /// logged and stored on the goal; a later tick retries.
    pub async fn tick(&self, now: i64) {
        let Some(rt) = self.runtime.as_ref() else {
            return;
        };
        self.reconcile(rt, now).await;
        {
            let _guard = self.lock.lock().await;
            match self.goals.delete_stale_drafts(self.now(now) - STALE_DRAFT_SECS).await {
                Ok(0) => {}
                Ok(deleted) => tracing::info!(deleted, "deleted drafts whose deploy never landed"),
                Err(err) => tracing::error!(error = %err, "could not delete stale drafts"),
            }
        }
        match self.goals.due(now - EXPIRY_GRACE_SECS).await {
            Ok(due) => {
                for goal in due {
                    let _guard = self.lock.lock().await;
                    if let Err(err) = self.expire(rt, goal.id, self.now(now)).await {
                        tracing::error!(goal = goal.id, error = %err, "could not expire goal");
                    }
                }
            }
            Err(err) => tracing::error!(error = %err, "could not list goals past their deadline"),
        }
        match self.goals.in_progress(now).await {
            Ok(goals) => {
                for goal in goals {
                    let _guard = self.lock.lock().await;
                    if let Err(err) = self.process(rt, goal.id, self.now(now)).await {
                        tracing::error!(goal = goal.id, error = %err, "could not process goal");
                    }
                }
            }
            Err(err) => tracing::error!(error = %err, "could not list goals in progress"),
        }
    }

    /// Asks the RPC about every wallet transaction (a draft's deploy, a fund
    /// or a completion) that was prepared but never applied: a wallet can
    /// send its signed XDR to the network without coming back. Landed ones
    /// are recorded (before the goal expires, releases or refunds, and before
    /// a draft is deleted); ones that failed or can no longer land (latest
    /// time plus [`LANDING_GRACE_SECS`]) are forgotten.
    async fn reconcile(&self, rt: &Runtime<T, X>, now: i64) {
        let open = match self.goals.open_wallet_txs().await {
            Ok(open) => open,
            Err(err) => {
                tracing::error!(error = %err, "could not list prepared transactions");
                return;
            }
        };
        for tx in open {
            let _guard = self.lock.lock().await;
            if let Err(err) = self.reconcile_one(rt, &tx.id, self.now(now)).await {
                tracing::error!(tx = %tx.id, error = %err, "could not check a prepared transaction");
            }
        }
    }

    async fn reconcile_one(&self, rt: &Runtime<T, X>, tx_id: &str, now: i64) -> Result<(), ApiError> {
        let Some(pending) = self.goals.pending(tx_id).await? else {
            return Ok(());
        };
        if pending.applied_at.is_some() {
            return Ok(());
        }
        let hash = hash_from_hex(&pending.tx_hash)
            .ok_or_else(|| RepoError::Corrupt(format!("transaction {} has hash {:?}", pending.id, pending.tx_hash)))?;
        match self.status(rt, hash).await? {
            TxStatus::Success { return_value } => {
                let goal = self.goals.goal(pending.goal_id).await?.ok_or(ApiError::GoalNotFound)?;
                tracing::warn!(goal = goal.id, tx = %pending.tx_hash, kind = pending.kind.as_str(), "a prepared transaction landed without coming back through the API; recording it");
                let confirmed = Confirmed {
                    return_value,
                    tw_contract_id: None,
                };
                self.apply(rt, &pending, &goal, confirmed, now).await?;
                if pending.kind == TxKind::Complete {
                    self.process(rt, goal.id, now).await?;
                }
            }
            TxStatus::Failed => self.goals.delete_pending(&pending.id).await?,
            TxStatus::NotFound => {
                let envelope = decode_envelope(&pending.unsigned_xdr)
                    .map_err(|e| RepoError::Corrupt(format!("stored transaction {}: {e}", pending.id)))?;
                if can_no_longer_land(&envelope, now - LANDING_GRACE_SECS) {
                    self.goals.delete_pending(&pending.id).await?;
                }
            }
        }
        Ok(())
    }

    /// Deadline passed while active: if the escrow holds nothing (no
    /// contributions recorded and no balance on-chain) the goal is expired;
    /// otherwise it goes to refunding. With nothing recorded yet but a fund
    /// transaction still open, it waits: that contribution may have landed
    /// and not be on the RPC yet. Must hold the lock.
    async fn expire(&self, rt: &Runtime<T, X>, goal_id: i64, now: i64) -> Result<(), ApiError> {
        let Some(goal) = self.goals.goal(goal_id).await? else {
            return Ok(());
        };
        if goal.status != GoalStatus::Active {
            return Ok(());
        }
        let contributions = self.goals.contributions(goal.id).await?;
        if contributions.is_empty() && self.has_open_fund(goal.id).await? {
            tracing::info!(goal = goal.id, "deadline passed; waiting for a contribution still on its way");
            return Ok(());
        }
        let next = if !contributions.is_empty() {
            GoalStatus::Refunding
        } else if self.escrow_state(rt, escrow_of(&goal)?).await?.balance > 0 {
            tracing::warn!(goal = goal.id, "the escrow holds USDC sent outside the backend; refunding it");
            GoalStatus::Refunding
        } else {
            GoalStatus::Expired
        };
        if self.goals.transition(goal.id, GoalStatus::Active, next, now).await? == Applied::Yes {
            tracing::info!(goal = goal.id, status = next.as_str(), "goal deadline passed");
        }
        Ok(())
    }

    /// Runs the pending platform steps of one goal. A failed step is stored
    /// as the goal's last error (and logged), not returned: the caller's own
    /// action already succeeded, and the worker retries it after a backoff
    /// ([`retry_delay`]). Must hold the lock.
    async fn process(&self, rt: &Runtime<T, X>, goal_id: i64, now: i64) -> Result<(), ApiError> {
        let Some(goal) = self.goals.goal(goal_id).await? else {
            return Ok(());
        };
        let result = match goal.status {
            GoalStatus::Completed => self.release_steps(rt, &goal, now).await,
            GoalStatus::Refunding => self.refund_steps(rt, &goal, now).await,
            _ => Ok(()),
        };
        if let Err(err) = result {
            let retry_at = now.saturating_add(retry_delay(goal.step_failures));
            tracing::warn!(goal = goal_id, status = goal.status.as_str(), error = %err, failures = goal.step_failures + 1, retry_at, "platform step failed; the worker retries it");
            self.goals.set_error(goal_id, &err.to_string(), retry_at, now).await?;
        }
        Ok(())
    }

    /// Pays a completed goal to the creator: approve the milestone and
    /// release `amount`. Whatever the escrow still holds after that (a
    /// contribution that landed over the target), or all of it when the
    /// creator disputed the escrow before the release, goes to the creator
    /// too, through a dispute and its resolution. Reads the escrow first and
    /// skips what is already done on-chain.
    async fn release_steps(&self, rt: &Runtime<T, X>, goal: &Goal, now: i64) -> Result<(), ApiError> {
        let escrow = escrow_of(goal)?;
        let EscrowOnChain { escrow: state, balance } = self.escrow_state(rt, escrow).await?;
        let flags = state.flags;
        if flags.resolved {
            // Paid out by a resolution (ours, if one was stored).
            self.step(rt, goal, &PlatformCall::Resolve(&[]), false, now).await?;
        } else {
            let leftover = if flags.released || flags.disputed {
                // Record our earlier attempts, if any.
                self.step(rt, goal, &PlatformCall::Approve, false, now).await?;
                self.step(rt, goal, &PlatformCall::Release, false, now).await?;
                balance
            } else {
                if balance < state.amount {
                    tracing::error!(goal = goal.id, %escrow, balance = %balance, amount = %state.amount, "the escrow holds less than it must release; needs a person");
                    return Err(ApiError::GoalConflict(format!(
                        "the escrow holds {balance} units, less than the {} it must release",
                        state.amount
                    )));
                }
                self.step(rt, goal, &PlatformCall::Approve, !state.all_approved(), now).await?;
                self.step(rt, goal, &PlatformCall::Release, true, now).await?;
                balance - state.amount
            };
            if leftover > 0 {
                let plan = vec![(goal.creator.clone(), leftover)];
                self.step(rt, goal, &PlatformCall::Dispute, !flags.disputed, now).await?;
                self.step(rt, goal, &PlatformCall::Resolve(&plan), true, now).await?;
            }
        }
        self.goals
            .transition(goal.id, GoalStatus::Completed, GoalStatus::Released, now)
            .await?;
        tracing::info!(goal = goal.id, "goal funds released to the creator");
        Ok(())
    }

    /// Refunds an expired goal: open a dispute (platform), then resolve it
    /// (dispute resolver) paying every contributor back and any excess to
    /// the creator ([`refund_plan`]). Reads the escrow first: a dispute the
    /// creator already opened is not opened again. Waits while a fund
    /// transaction of the goal is still open: a contribution that landed but
    /// is not recorded yet must go back to its contributor, not count as the
    /// creator's excess.
    async fn refund_steps(&self, rt: &Runtime<T, X>, goal: &Goal, now: i64) -> Result<(), ApiError> {
        let escrow = escrow_of(goal)?;
        let EscrowOnChain { escrow: state, balance } = self.escrow_state(rt, escrow).await?;
        let flags = state.flags;
        if flags.released {
            tracing::error!(goal = goal.id, %escrow, "the escrow of a refunding goal was released; needs a person");
            return Err(ApiError::GoalConflict(
                "the escrow was released while the goal was refunding".into(),
            ));
        }
        if flags.resolved {
            self.step(rt, goal, &PlatformCall::Dispute, false, now).await?;
            self.step(rt, goal, &PlatformCall::Resolve(&[]), false, now).await?;
        } else {
            if self.has_open_fund(goal.id).await? {
                tracing::info!(goal = goal.id, "refund waits for a contribution still on its way");
                return Ok(());
            }
            let contributions = self.goals.contributions(goal.id).await?;
            match refund_plan(&contributions, balance, &goal.creator) {
                Ok(plan) => {
                    self.step(rt, goal, &PlatformCall::Dispute, !flags.disputed, now).await?;
                    self.step(rt, goal, &PlatformCall::Resolve(&plan), true, now).await?;
                }
                Err(RefundPlanError::Empty) => {
                    tracing::warn!(goal = goal.id, %escrow, "refunding goal whose escrow holds nothing; nothing to pay back");
                }
                Err(err) => {
                    tracing::error!(goal = goal.id, %escrow, error = %err, "cannot refund the goal; needs a person");
                    return Err(ApiError::GoalConflict(format!("cannot refund: {err}")));
                }
            }
        }
        self.goals
            .transition(goal.id, GoalStatus::Refunding, GoalStatus::Refunded, now)
            .await?;
        tracing::info!(goal = goal.id, "goal contributions refunded");
        Ok(())
    }

    /// Runs one platform step unless the goal already recorded it. An
    /// earlier attempt stored before it was sent is checked first (recorded
    /// if it landed, sent again while it can still land). `needed` false
    /// means the escrow shows the step done: only an earlier attempt that
    /// succeeded is recorded, nothing is sent.
    async fn step(
        &self,
        rt: &Runtime<T, X>,
        goal: &Goal,
        call: &PlatformCall<'_>,
        needed: bool,
        now: i64,
    ) -> Result<(), ApiError> {
        let step = step_of(call);
        let recorded = match step {
            Step::Approve => &goal.approve_tx,
            Step::Release => &goal.release_tx,
            Step::Dispute => &goal.dispute_tx,
            Step::Resolve => &goal.resolve_tx,
        };
        if recorded.is_some() || self.resume_step(rt, goal.id, step, needed, now).await? || !needed {
            return Ok(());
        }
        let escrow = escrow_of(goal)?;
        let key = match call {
            PlatformCall::Resolve(_) => &rt.dispute_resolver,
            _ => &rt.platform,
        };
        let unsigned = match call {
            PlatformCall::Approve => tw::approve(&rt.tw, escrow, key.address()).await,
            PlatformCall::Release => tw::release(&rt.tw, escrow, key.address()).await,
            PlatformCall::Dispute => tw::dispute(&rt.tw, escrow, key.address()).await,
            PlatformCall::Resolve(plan) => tw::resolve(&rt.tw, escrow, key.address(), plan).await,
        }
        .map_err(step_tw_error)?;
        let hash = self.platform_tx(rt, goal, key, call, &unsigned, now).await?;
        self.goals.record_step(goal.id, step, &hash, now).await?;
        Ok(())
    }

    /// Whether an earlier, stored attempt of `step` landed (and is now
    /// recorded). Forgets attempts that failed or can no longer land. One
    /// that can still land is sent again only while the step is `needed`:
    /// when the escrow already shows it done, nothing is sent and it is not
    /// recorded until the RPC shows it succeeded (the caller moves on, since
    /// the step is done either way).
    async fn resume_step(
        &self,
        rt: &Runtime<T, X>,
        goal_id: i64,
        step: Step,
        needed: bool,
        now: i64,
    ) -> Result<bool, ApiError> {
        let Some(stored) = self.goals.open_step_tx(goal_id, step).await? else {
            return Ok(false);
        };
        let corrupt = |what: String| RepoError::Corrupt(format!("platform transaction {}: {what}", stored.tx_hash));
        let hash = hash_from_hex(&stored.tx_hash).ok_or_else(|| corrupt("bad hash".into()))?;
        match self.status(rt, hash).await? {
            TxStatus::Success { .. } => {}
            TxStatus::Failed => {
                self.goals.delete_step_tx(&stored.tx_hash).await?;
                return Ok(false);
            }
            TxStatus::NotFound => {
                let envelope = decode_envelope(&stored.signed_xdr).map_err(|e| corrupt(e.to_string()))?;
                if can_no_longer_land(&envelope, now - LANDING_GRACE_SECS) {
                    self.goals.delete_step_tx(&stored.tx_hash).await?;
                    return Ok(false);
                }
                if !needed {
                    // The escrow shows the step done (most likely this very
                    // transaction, not on the RPC yet): nothing to send. Not
                    // recorded either: it may still fail, and the goal must
                    // never point at a failed transaction. The row stays open:
                    // while the goal is still in progress, a later tick
                    // records it once the RPC shows it succeeded.
                    tracing::info!(goal = goal_id, step = step.as_str(), tx = %stored.tx_hash, "the escrow shows the step done; the stored attempt is not visible yet, so it is neither sent again nor recorded");
                    return Ok(false);
                }
                // Still valid: the same transaction again, never a second one.
                self.send_and_confirm(rt, &envelope, hash, TxStatus::NotFound).await?;
            }
        }
        self.goals.record_step(goal_id, step, &stored.tx_hash, now).await?;
        tracing::info!(goal = goal_id, step = step.as_str(), tx = %stored.tx_hash, "an earlier attempt of a platform step landed");
        Ok(true)
    }

    /// Checks a Trustless Work transaction for `call`, signs it with `key`,
    /// stores it, sends it and waits for it. Returns its hash (hex).
    async fn platform_tx(
        &self,
        rt: &Runtime<T, X>,
        goal: &Goal,
        key: &PlatformKey,
        call: &PlatformCall<'_>,
        unsigned: &str,
        now: i64,
    ) -> Result<String, ApiError> {
        let step = step_of(call);
        let escrow = escrow_of(goal)?;
        let mut envelope = decode_from_tw(unsigned)?;
        let expiry = u64::try_from(now.saturating_add(PLATFORM_TX_TTL_SECS)).unwrap_or(0);
        cap_max_time(&mut envelope, expiry)
            .map_err(|e| ApiError::TrustlessWork(format!("returned a {} transaction that {e}", step.as_str())))?;
        if let Err(problem) = verify::check_platform_tx(&envelope, key.address(), escrow, rt.tw_fee_address, call) {
            tracing::error!(goal = goal.id, step = step.as_str(), %problem, "refused to sign a Trustless Work transaction");
            return Err(ApiError::TrustlessWork(format!(
                "returned a {} transaction the platform does not sign: {problem}",
                step.as_str()
            )));
        }
        key.sign(&mut envelope, rt.network_id)
            .map_err(|e| ApiError::TrustlessWork(format!("could not sign its transaction: {e}")))?;
        let hash = tx_hash(&envelope, rt.network_id).map_err(|e| ApiError::TrustlessWork(e.to_string()))?;
        let stored = StepTx {
            tx_hash: hex(&hash),
            signed_xdr: encode_envelope(&envelope).map_err(|e| ApiError::TrustlessWork(e.to_string()))?,
        };
        // Stored before it is sent: if we stop before recording the step,
        // the next attempt finds this transaction instead of building another.
        self.goals.insert_step_tx(goal.id, step, &stored, now).await?;
        let landed = self.status(rt, hash).await?;
        if landed == TxStatus::Failed {
            return Err(ApiError::TransactionFailed(format!("transaction {} failed", hex(&hash))));
        }
        self.send_and_confirm(rt, &envelope, hash, landed).await?;
        Ok(stored.tx_hash)
    }

    // ------------------------------------------------------------ chain

    async fn status(&self, rt: &Runtime<T, X>, hash: [u8; 32]) -> Result<TxStatus, ApiError> {
        rt.chain.transaction(hash).await.map_err(|e| ApiError::Chain(e.to_string()))
    }

    async fn escrow_state(&self, rt: &Runtime<T, X>, escrow: &str) -> Result<EscrowOnChain, ApiError> {
        rt.chain
            .escrow(escrow, &rt.usdc_token)
            .await
            .map_err(|e| ApiError::Chain(format!("could not read the escrow: {e}")))
    }

    /// Sends `signed` through Trustless Work (unless `landed` says it is
    /// already on-chain) and polls the RPC until it succeeds or fails.
    async fn send_and_confirm(
        &self,
        rt: &Runtime<T, X>,
        signed: &TransactionEnvelope,
        hash: [u8; 32],
        landed: TxStatus,
    ) -> Result<Confirmed, ApiError> {
        if let TxStatus::Success { return_value } = landed {
            return Ok(Confirmed {
                return_value,
                tw_contract_id: None,
            });
        }
        let xdr = encode_envelope(signed).map_err(|e| ApiError::InvalidTransaction(e.to_string()))?;
        let tw_contract_id = match tw::send_transaction(&rt.tw, &xdr).await {
            Ok(contract_id) => contract_id,
            Err(err) => {
                // The API may report an error for a transaction that landed
                // (or failed) anyway: the RPC has the last word.
                return match self.status(rt, hash).await? {
                    TxStatus::Success { return_value } => Ok(Confirmed {
                        return_value,
                        tw_contract_id: None,
                    }),
                    TxStatus::Failed => {
                        tracing::warn!(tx = %hex(&hash), error = %err, "transaction failed on-chain");
                        Err(ApiError::TransactionFailed(format!("transaction {} failed", hex(&hash))))
                    }
                    TxStatus::NotFound => Err(err.into()),
                };
            }
        };
        let attempts = self.confirmation.attempts.max(1);
        for attempt in 1..=attempts {
            match self.status(rt, hash).await? {
                TxStatus::Success { return_value } => {
                    return Ok(Confirmed {
                        return_value,
                        tw_contract_id,
                    })
                }
                TxStatus::Failed => {
                    return Err(ApiError::TransactionFailed(format!("transaction {} failed", hex(&hash))));
                }
                TxStatus::NotFound if attempt < attempts => tokio::time::sleep(self.confirmation.interval).await,
                TxStatus::NotFound => {}
            }
        }
        Err(ApiError::Chain(format!(
            "transaction {} was sent but is not confirmed yet; send the same signed XDR again to check",
            hex(&hash)
        )))
    }

    // ---------------------------------------------------------- helpers

    /// Whether a fund transaction of the goal is prepared and not applied:
    /// the worker forgets it only once it failed or can no longer land.
    async fn has_open_fund(&self, goal_id: i64) -> Result<bool, ApiError> {
        let txs = self.goals.pending_for_goal(goal_id).await?;
        Ok(txs.iter().any(|tx| tx.kind == TxKind::Fund && tx.applied_at.is_none()))
    }

    async fn visible_goal(&self, id: i64) -> Result<Goal, ApiError> {
        match self.goals.goal(id).await? {
            Some(goal) if goal.status != GoalStatus::Draft => Ok(goal),
            _ => Err(ApiError::GoalNotFound),
        }
    }

    async fn view(&self, goal: Goal) -> Result<GoalView, ApiError> {
        let contributions = self.goals.contributions(goal.id).await?;
        Ok(GoalView::new(goal, &contributions))
    }
}

/// Trustless Work failures as the browser sees them: our own message, never
/// their raw text (it stays in the log). A refusal of what was asked (bad
/// request, unknown escrow, conflicting state) is the client's 400 or 409;
/// the rest (our key, their quota, their outage) is a 502.
impl From<TwError> for ApiError {
    fn from(err: TwError) -> Self {
        tracing::warn!(error = %err, "Trustless Work request failed");
        match err {
            TwError::Rejected { status: 400 | 422, .. } => {
                Self::InvalidGoal("Trustless Work refused to build this transaction; check the amount and the wallet".into())
            }
            TwError::Rejected { status: 404 | 409, .. } => {
                Self::GoalConflict("Trustless Work cannot act on this escrow in its current state".into())
            }
            TwError::Rejected { .. } => Self::TrustlessWork("refused the request; try again in a moment".into()),
            TwError::Transport(_) => Self::TrustlessWork("could not be reached; try again in a moment".into()),
            TwError::Unexpected(_) => Self::TrustlessWork("returned an unexpected response".into()),
        }
    }
}

/// Trustless Work failure of a platform step: kept whole, since it only goes
/// to the goal's `last_error` and the log, never to the browser.
fn step_tw_error(err: TwError) -> ApiError {
    ApiError::TrustlessWork(err.to_string())
}

/// A transaction from Trustless Work that is not what was asked for.
fn refused_by_check(problem: String) -> ApiError {
    tracing::error!(%problem, "Trustless Work returned a transaction that does not match the request");
    ApiError::TrustlessWork(format!("returned a transaction that does not match the request: {problem}"))
}

fn step_of(call: &PlatformCall<'_>) -> Step {
    match call {
        PlatformCall::Approve => Step::Approve,
        PlatformCall::Release => Step::Release,
        PlatformCall::Dispute => Step::Dispute,
        PlatformCall::Resolve(_) => Step::Resolve,
    }
}

/// Whether `envelope` expired before `cutoff` (unix seconds): it has an
/// upper time bound and it is earlier. Without one it could still land.
fn can_no_longer_land(envelope: &TransactionEnvelope, cutoff: i64) -> bool {
    matches!(time_bounds(envelope), Some((_, max)) if max > 0 && i128::from(max) < i128::from(cutoff))
}

/// Sets the latest time a wallet transaction prepared at `now` may land
/// (the ledger's close time is at most it): [`WALLET_TX_TTL_SECS`] later,
/// and for a fund or a completion of `goal`, before its deadline too.
fn set_wallet_expiry(envelope: &mut TransactionEnvelope, now: i64, goal: Option<&Goal>) -> Result<(), ApiError> {
    let mut latest = now.saturating_add(WALLET_TX_TTL_SECS);
    if let Some(goal) = goal {
        latest = latest.min(goal.deadline - 1);
    }
    let latest = u64::try_from(latest).map_err(|_| match goal {
        Some(goal) => ApiError::from(RepoError::Corrupt(format!("goal {} has deadline {}", goal.id, goal.deadline))),
        None => ApiError::InvalidGoal(format!("{now} is not a time")),
    })?;
    cap_max_time(envelope, latest).map_err(|e| ApiError::GoalConflict(format!("this transaction cannot land in time: {e}")))
}

/// How long the worker waits before retrying a goal whose platform steps
/// failed `failures` times in a row before this one: doubles from
/// [`STEP_RETRY_MIN_SECS`] up to [`STEP_RETRY_MAX_SECS`].
fn retry_delay(failures: i64) -> i64 {
    let doublings = u32::try_from(failures.clamp(0, 16)).unwrap_or(16);
    STEP_RETRY_MIN_SECS.saturating_mul(1 << doublings).min(STEP_RETRY_MAX_SECS)
}

fn live_goal_conflict(handle: &str) -> ApiError {
    ApiError::GoalConflict(format!("@{handle} already has a live goal; it has to end before another one starts"))
}

fn account(raw: &str) -> Result<String, ApiError> {
    let address = raw.trim();
    if account_public_key(address).is_none() {
        return Err(ApiError::InvalidGoal("contributor must be a G... account address".into()));
    }
    canonical_address(address).ok_or_else(|| ApiError::InvalidGoal("contributor is not a valid address".into()))
}

fn is_contract(id: &str) -> bool {
    id.starts_with('C') && canonical_address(id).as_deref() == Some(id)
}

fn escrow_of(goal: &Goal) -> Result<&str, ApiError> {
    goal.escrow_id
        .as_deref()
        .ok_or_else(|| RepoError::Corrupt(format!("goal {} is {} without an escrow", goal.id, goal.status.as_str())).into())
}

fn decode_from_tw(xdr: &str) -> Result<TransactionEnvelope, ApiError> {
    decode_envelope(xdr).map_err(|e| ApiError::TrustlessWork(format!("returned an unusable transaction: {e}")))
}

/// The transaction Trustless Work built must be paid and signed by `expected`.
fn check_source(envelope: &TransactionEnvelope, expected: &str) -> Result<(), ApiError> {
    match source_account(envelope) {
        Some(source) if source == expected => Ok(()),
        other => Err(ApiError::TrustlessWork(format!(
            "returned a transaction for {} instead of {expected}",
            other.as_deref().unwrap_or("an unknown account")
        ))),
    }
}

fn check_can_fund(
    goal: &Goal,
    contributions: &[Contribution],
    contributor: &str,
    amount: i128,
    now: i64,
) -> Result<(), ApiError> {
    if goal.status != GoalStatus::Active {
        return Err(ApiError::GoalConflict(format!(
            "the goal is {}, it no longer takes contributions",
            goal.status.as_str()
        )));
    }
    if now >= goal.deadline {
        return Err(ApiError::GoalConflict("the goal's deadline has passed".into()));
    }
    let raised = Raised::of(contributions);
    let remaining = goal.target - raised.total;
    if remaining <= 0 {
        return Err(ApiError::GoalConflict("the goal is already fully funded".into()));
    }
    if amount > remaining {
        return Err(ApiError::GoalConflict(format!(
            "only {} USDC ({remaining} units) are left to reach the target",
            usdc_text(remaining)
        )));
    }
    let new_wallet = !contributions.iter().any(|c| c.contributor == contributor);
    if new_wallet && raised.contributors >= MAX_CONTRIBUTORS {
        return Err(ApiError::GoalConflict(format!(
            "the goal already has {MAX_CONTRIBUTORS} contributors, the most one escrow can refund"
        )));
    }
    Ok(())
}

fn check_can_complete(goal: &Goal, contributions: &[Contribution], now: i64) -> Result<(), ApiError> {
    if goal.status != GoalStatus::Active {
        return Err(ApiError::GoalConflict(format!("the goal is {}, it cannot be completed", goal.status.as_str())));
    }
    if now >= goal.deadline {
        return Err(ApiError::GoalConflict(
            "the goal's deadline has passed; its contributions are refunded".into(),
        ));
    }
    let raised = Raised::of(contributions).total;
    if raised < goal.target {
        return Err(ApiError::GoalConflict(format!(
            "the goal is not fully funded yet ({} of {} USDC)",
            usdc_text(raised),
            usdc_text(goal.target)
        )));
    }
    Ok(())
}

/// Units as USDC with two decimals, for messages.
fn usdc_text(units: i128) -> String {
    let cents = units / (USDC_UNIT / 100);
    format!("{}.{:02}", cents / 100, cents % 100)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sqlx::sqlite::SqlitePool;

    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;
    use crate::modules::creators::repository::{insert as insert_creator, SqliteCreatorRepository};
    use crate::modules::goals::chain::mock::MockChain;
    use crate::modules::goals::escrow::test_support::{escrow_val, fresh};
    use crate::modules::goals::repository::SqliteGoalRepository;
    use crate::modules::goals::trustless::mock::MockTw;
    use crate::stellar_tx::test_support::{
        address_arg, call_envelope, deploy_return, distributions_arg, i128_arg, string_arg, symbol, u32_arg,
        with_source_auth,
    };
    use crate::modules::goals::verify::TRUSTLESS_WORK_TESTNET_FEE_ADDRESS;
    use crate::stellar_tx::TESTNET_PASSPHRASE;

    type Service = GoalService<SqliteGoalRepository, SqliteCreatorRepository, MockTw, MockChain>;

    const NOW: i64 = 1_765_000_000;
    const DEADLINE: i64 = NOW + 3600;
    /// When the worker expires a goal.
    const EXPIRES: i64 = DEADLINE + EXPIRY_GRACE_SECS;
    const ESCROW: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";
    const DEPLOYER: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
    const USDC_ISSUER: &str = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const USDC: i128 = USDC_UNIT;

    fn key(seed: u8) -> PlatformKey {
        PlatformKey::from_seed(&[seed; 32]).expect("key")
    }

    struct World {
        service: Service,
        creator: PlatformKey,
        platform: PlatformKey,
        resolver: PlatformKey,
        pool: SqlitePool,
    }

    impl World {
        fn rt(&self) -> &Runtime<MockTw, MockChain> {
            self.service.runtime.as_ref().expect("runtime")
        }

        fn tw(&self) -> &MockTw {
            &self.rt().tw
        }

        fn chain(&self) -> &MockChain {
            &self.rt().chain
        }

        /// Queues a Trustless Work response carrying `envelope` unsigned.
        fn queue_xdr(&self, envelope: &TransactionEnvelope) {
            self.tw().push(Ok(json!({
                "status": "SUCCESS",
                "unsignedTransaction": encode_envelope(envelope).expect("xdr"),
            })));
        }

        fn queue_sent(&self) {
            self.tw().push(Ok(json!({ "status": "SUCCESS", "message": "sent" })));
        }

        fn hash(&self, envelope: &TransactionEnvelope) -> [u8; 32] {
            tx_hash(envelope, network_id(TESTNET_PASSPHRASE)).expect("hash")
        }

        /// Hash of a platform transaction as the backend signs it at `now`
        /// (it sets its own expiry first).
        fn platform_hash(&self, envelope: &TransactionEnvelope, now: i64) -> [u8; 32] {
            let mut capped = envelope.clone();
            let expiry = u64::try_from(now + PLATFORM_TX_TTL_SECS).expect("expiry");
            cap_max_time(&mut capped, expiry).expect("cap");
            self.hash(&capped)
        }

        fn sign(&self, key: &PlatformKey, envelope: &TransactionEnvelope) -> SubmitRequest {
            let mut signed = envelope.clone();
            key.sign(&mut signed, network_id(TESTNET_PASSPHRASE)).expect("sign");
            SubmitRequest {
                signed_xdr: encode_envelope(&signed).expect("xdr"),
            }
        }

        /// The prepared transaction, signed by `key` (what the wallet does).
        fn sign_prepared(&self, key: &PlatformKey, prepared: &PreparedTx) -> SubmitRequest {
            self.sign(key, &decode_envelope(&prepared.unsigned_xdr).expect("prepared xdr"))
        }

        fn prepared_hash(&self, prepared: &PreparedTx) -> [u8; 32] {
            hash_from_hex(&prepared.transaction_id).expect("hash")
        }

        fn approve_tx(&self, seq: i64) -> TransactionEnvelope {
            with_source_auth(call_envelope(
                &self.platform,
                ESCROW,
                "approve_milestone",
                vec![u32_arg(0), address_arg(self.platform.address())],
                seq,
            ))
        }

        fn release_tx(&self, seq: i64) -> TransactionEnvelope {
            with_source_auth(call_envelope(
                &self.platform,
                ESCROW,
                "release_funds",
                vec![address_arg(self.platform.address()), address_arg(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS)],
                seq,
            ))
        }

        fn dispute_tx(&self, seq: i64) -> TransactionEnvelope {
            with_source_auth(call_envelope(
                &self.platform,
                ESCROW,
                "dispute_escrow",
                vec![address_arg(self.platform.address())],
                seq,
            ))
        }

        fn resolve_tx(&self, plan: &[(String, i128)], seq: i64) -> TransactionEnvelope {
            with_source_auth(call_envelope(
                &self.resolver,
                ESCROW,
                "resolve_dispute",
                vec![address_arg(self.resolver.address()), address_arg(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS), distributions_arg(plan)],
                seq,
            ))
        }

        /// A deploy whose escrow argument the check cannot decode (checked
        /// on-chain once it lands).
        fn deploy_tx(&self, seq: i64) -> TransactionEnvelope {
            call_envelope(
                &self.creator,
                DEPLOYER,
                "tw_new_single_release_escrow",
                vec![
                    address_arg(self.creator.address()),
                    ScVal::Void,
                    ScVal::Void,
                    symbol("initialize_escrow"),
                    ScVal::Void,
                ],
                seq,
            )
        }

        /// The fresh escrow `goal_id` asked for, holding `balance`.
        async fn escrow_for(&self, goal_id: i64, balance: i128) -> EscrowOnChain {
            let goal = self.goal(goal_id).await;
            let expected = self.rt().expected_escrow(goal.engagement_id.as_deref(), &goal.creator, goal.target);
            EscrowOnChain {
                escrow: fresh(&expected),
                balance,
            }
        }

        /// Prepares a goal of `target` units (the escrow the deploy creates
        /// is the right one); returns the prepared deploy.
        async fn prepare(&self, target: i128, seq: i64) -> (PreparedTx, TransactionEnvelope) {
            let deploy = self.deploy_tx(seq);
            self.queue_xdr(&deploy);
            let prepared = self
                .service
                .prepare_goal("ana", &goal_request(target), NOW)
                .await
                .expect("prepare goal");
            (prepared, deploy)
        }

        /// Creates and deploys a goal of `target` units; returns its id.
        async fn active_goal(&self, target: i128) -> i64 {
            let (prepared, _) = self.prepare(target, 1).await;
            let state = self.escrow_for(prepared.goal_id, 0).await;
            self.chain().set_escrow(ESCROW, state);
            *self.chain().return_value.lock().expect("lock") = Some(deploy_return(ESCROW));
            self.queue_sent();
            let view = self
                .service
                .submit(&prepared.transaction_id, &self.sign_prepared(&self.creator, &prepared), NOW + 1)
                .await
                .expect("submit deploy");
            *self.chain().return_value.lock().expect("lock") = None;
            assert_eq!(view.status, "active");
            prepared.goal_id
        }

        async fn prepare_fund(&self, goal_id: i64, who: &PlatformKey, amount: i128, seq: i64) -> Result<PreparedTx, ApiError> {
            self.prepare_fund_at(goal_id, who, amount, seq, NOW + 2).await
        }

        async fn prepare_fund_at(
            &self,
            goal_id: i64,
            who: &PlatformKey,
            amount: i128,
            seq: i64,
            at: i64,
        ) -> Result<PreparedTx, ApiError> {
            let fund = call_envelope(
                who,
                ESCROW,
                "fund_escrow",
                vec![address_arg(who.address()), ScVal::Void, i128_arg(amount)],
                seq,
            );
            self.queue_xdr(&fund);
            let request = ContributeRequest {
                contributor: who.address().into(),
                amount: amount.to_string(),
            };
            self.service.prepare_contribution(goal_id, &request, at).await
        }

        /// A contribution through the API; the mock escrow's balance grows
        /// when it lands.
        async fn contribute(&self, goal_id: i64, who: &PlatformKey, amount: i128, seq: i64) -> Result<GoalView, ApiError> {
            let prepared = self.prepare_fund(goal_id, who, amount, seq).await?;
            self.queue_sent();
            let view = self
                .service
                .submit(&prepared.transaction_id, &self.sign_prepared(who, &prepared), NOW + 3)
                .await?;
            self.chain().update_escrow(ESCROW, |e| e.balance += amount);
            Ok(view)
        }

        async fn prepare_complete(&self, goal_id: i64, seq: i64) -> PreparedTx {
            let complete = call_envelope(
                &self.creator,
                ESCROW,
                "change_milestone_status",
                vec![u32_arg(0), string_arg("completed"), string_arg("link"), address_arg(self.creator.address())],
                seq,
            );
            self.queue_xdr(&complete);
            let request = CompleteRequest {
                evidence: Some("https://youtu.be/review".into()),
            };
            self.service.prepare_completion(goal_id, &request, NOW + 4).await.expect("prepare complete")
        }

        async fn goal(&self, goal_id: i64) -> Goal {
            SqliteGoalRepository::new(self.pool.clone())
                .goal(goal_id)
                .await
                .expect("query")
                .expect("goal")
        }

        async fn goal_count(&self) -> i64 {
            sqlx::query_scalar("SELECT COUNT(*) FROM goals").fetch_one(&self.pool).await.expect("count")
        }
    }

    fn goal_request(target: i128) -> NewGoalRequest {
        NewGoalRequest {
            title: "Cámara nueva".into(),
            description: "Subo el review en video".into(),
            target: target.to_string(),
            deadline: DEADLINE,
        }
    }

    async fn world() -> World {
        let pool = connect_in_memory().await;
        let creator = key(1);
        let mut conn = pool.acquire().await.expect("connection");
        let record = NewCreator {
            owner: creator.address().into(),
            handle: "ana".into(),
            price: 10_000_000,
            event_id: "0026139316408467456-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        insert_creator(&mut conn, &record).await.expect("creator");
        drop(conn);
        let platform = key(2);
        let resolver = key(3);
        let runtime = Runtime::new(
            MockTw::default(),
            MockChain::default(),
            platform.clone(),
            resolver.clone(),
            TESTNET_PASSPHRASE.into(),
            USDC_ISSUER.into(),
        )
        .expect("runtime");
        let service = GoalService::new(
            SqliteGoalRepository::new(pool.clone()),
            SqliteCreatorRepository::new(pool.clone()),
            Some(runtime),
        )
        .with_confirmation(Confirmation {
            attempts: 2,
            interval: Duration::ZERO,
        })
        // Tests pass their own times; the wall clock never wins.
        .with_clock(|| 0);
        World {
            service,
            creator,
            platform,
            resolver,
            pool,
        }
    }

    #[tokio::test]
    async fn goals_off_still_reads_but_never_writes() {
        let pool = connect_in_memory().await;
        let service: Service = GoalService::new(
            SqliteGoalRepository::new(pool.clone()),
            SqliteCreatorRepository::new(pool),
            None,
        );
        assert!(!service.enabled());
        let err = service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("off");
        assert!(matches!(err, ApiError::GoalsUnavailable), "{err:?}");
        let err = service.current("ana").await.expect_err("no creator");
        assert!(matches!(err, ApiError::CreatorNotFound), "{err:?}");
        service.tick(NOW).await;
    }

    #[test]
    fn runtime_derives_the_usdc_contract() {
        let rt = Runtime::new((), (), key(2), key(3), TESTNET_PASSPHRASE.into(), USDC_ISSUER.into()).expect("runtime");
        assert_eq!(rt.usdc_token, DEPLOYER);
        assert!(Runtime::new((), (), key(2), key(3), TESTNET_PASSPHRASE.into(), ESCROW.into()).is_err());
    }

    #[tokio::test]
    async fn creator_deploys_the_escrow() {
        let w = world().await;
        let err = w.service.current("ana").await.expect_err("no goal yet");
        assert!(matches!(err, ApiError::GoalNotFound), "{err:?}");

        let goal_id = w.active_goal(50 * USDC).await;

        let deploy = &w.tw().calls_to("/deployer/single-release")[0];
        assert_eq!(deploy["signer"], w.creator.address());
        let engagement = w.goal(goal_id).await.engagement_id.expect("engagement id");
        assert_eq!(deploy["engagementId"], engagement);
        assert_eq!(engagement, format!("coffeeonchain-ana-{NOW}"));
        assert_eq!(deploy["roles"]["approver"], w.platform.address());
        assert_eq!(deploy["roles"]["disputeResolver"], w.resolver.address());
        assert_eq!(deploy["roles"]["receiver"], w.creator.address());
        // The escrow was read with the USDC contract before activation.
        assert_eq!(w.chain().tokens.lock().expect("lock").as_slice(), [DEPLOYER.to_string()]);

        let view = w.service.current("ana").await.expect("goal");
        assert_eq!(view.id, goal_id);
        assert_eq!(view.escrow_id.as_deref(), Some(ESCROW));
        assert_eq!(view.target, (50 * USDC).to_string());
        assert_eq!(view.raised, "0");

        // One live goal per creator.
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW + 5).await.expect_err("second");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
    }

    #[tokio::test]
    async fn signed_xdr_must_be_the_prepared_transaction() {
        let w = world().await;
        let (prepared, mut deploy) = w.prepare(USDC, 1).await;
        assert_eq!(prepared.network_passphrase, TESTNET_PASSPHRASE);
        // The id is the hash of the deploy with the backend's expiry.
        cap_max_time(&mut deploy, u64::try_from(NOW + WALLET_TX_TTL_SECS).expect("expiry")).expect("cap");
        assert_eq!(prepared.transaction_id, hex(&w.hash(&deploy)));

        let other = w.deploy_tx(2);
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign(&w.creator, &other), NOW)
            .await
            .expect_err("other tx");
        assert!(matches!(err, ApiError::InvalidTransaction(_)), "{err:?}");

        let unsigned = SubmitRequest {
            signed_xdr: prepared.unsigned_xdr.clone(),
        };
        let err = w.service.submit(&prepared.transaction_id, &unsigned, NOW).await.expect_err("unsigned");
        assert!(matches!(err, ApiError::InvalidTransaction(_)), "{err:?}");

        let garbage = SubmitRequest {
            signed_xdr: "garbage".into(),
        };
        let err = w.service.submit(&prepared.transaction_id, &garbage, NOW).await.expect_err("garbage");
        assert!(matches!(err, ApiError::InvalidTransaction(_)), "{err:?}");

        let err = w.service.submit("nope", &unsigned, NOW).await.expect_err("unknown id");
        assert!(matches!(err, ApiError::TransactionNotFound), "{err:?}");
        // Nothing was sent.
        assert!(w.tw().calls_to("/helper/send-transaction").is_empty());
    }

    /// M (submit): the prepared transaction signed by someone else, or with
    /// the signer's hint over bytes that do not verify, is refused before
    /// anything reaches Trustless Work.
    #[tokio::test]
    async fn signed_xdr_must_carry_the_signers_signature() {
        let w = world().await;
        let (prepared, _) = w.prepare(USDC, 1).await;
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&key(9), &prepared), NOW)
            .await
            .expect_err("another signer");
        assert!(matches!(&err, ApiError::InvalidTransaction(m) if m.contains("signature")), "{err:?}");

        let mut forged = decode_envelope(&w.sign_prepared(&w.creator, &prepared).signed_xdr).expect("xdr");
        let TransactionEnvelope::Tx(e) = &mut forged else { panic!("v1") };
        let mut signatures = e.signatures.to_vec();
        signatures[0].signature = stellar_xdr::Signature(vec![1u8; 64].try_into().expect("bytes"));
        e.signatures = signatures.try_into().expect("signatures");
        let forged = SubmitRequest {
            signed_xdr: encode_envelope(&forged).expect("xdr"),
        };
        let err = w.service.submit(&prepared.transaction_id, &forged, NOW).await.expect_err("forged");
        assert!(matches!(err, ApiError::InvalidTransaction(_)), "{err:?}");
        assert!(w.tw().calls_to("/helper/send-transaction").is_empty(), "nothing sent");
        assert!(w.chain().seen.lock().expect("lock").is_empty(), "the RPC was not even asked");
    }

    /// A signed transaction past its latest time is never sent (Trustless
    /// Work would only spend a request on it). Within [`LANDING_GRACE_SECS`]
    /// of that time it may still have landed without the RPC showing it, so
    /// the answer is not a definite "no" (502, the wallet keeps it and asks
    /// again); only past the grace is it refused for good.
    #[tokio::test]
    async fn an_expired_transaction_is_not_sent() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::NotFound]);
        let latest = NOW + 2 + WALLET_TX_TTL_SECS;
        let sends = w.tw().calls_to("/helper/send-transaction").len();
        let signed = w.sign_prepared(&bob, &prepared);

        let err = w
            .service
            .submit(&prepared.transaction_id, &signed, latest + 1)
            .await
            .expect_err("expired, maybe landed");
        assert!(matches!(&err, ApiError::Chain(m) if m.contains("not visible yet")), "{err:?}");
        let err = w
            .service
            .submit(&prepared.transaction_id, &signed, latest + LANDING_GRACE_SECS)
            .await
            .expect_err("last second of the grace");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");

        let err = w
            .service
            .submit(&prepared.transaction_id, &signed, latest + LANDING_GRACE_SECS + 1)
            .await
            .expect_err("dead");
        assert!(matches!(&err, ApiError::InvalidTransaction(m) if m.contains("expired")), "{err:?}");
        assert_eq!(w.tw().calls_to("/helper/send-transaction").len(), sends, "never sent");
        assert_eq!(w.service.by_id(goal_id).await.expect("goal").raised, "0");
    }

    #[tokio::test]
    async fn tw_transaction_for_another_account_is_refused() {
        let w = world().await;
        let intruder = key(9);
        w.queue_xdr(&call_envelope(&intruder, DEPLOYER, "tw_new_single_release_escrow", vec![], 1));
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("wrong source");
        assert!(matches!(err, ApiError::TrustlessWork(_)), "{err:?}");
        assert_eq!(w.goal_count().await, 0, "no draft left behind");
    }

    /// M5: the deploy XDR initializes an escrow paying someone else.
    #[tokio::test]
    async fn deploy_initializing_a_foreign_escrow_is_refused() {
        let w = world().await;
        let rt = w.rt();
        let engagement = format!("coffeeonchain-ana-{NOW}");
        let mut stolen = fresh(&rt.expected_escrow(Some(&engagement), w.creator.address(), USDC));
        stolen.roles.receiver = key(9).address().into();
        let deploy = call_envelope(
            &w.creator,
            DEPLOYER,
            "tw_new_single_release_escrow",
            vec![
                address_arg(w.creator.address()),
                ScVal::Void,
                ScVal::Void,
                symbol("initialize_escrow"),
                ScVal::Vec(Some(vec![escrow_val(&stolen)].try_into().expect("vec"))),
            ],
            1,
        );
        w.queue_xdr(&deploy);
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("foreign escrow");
        assert!(matches!(&err, ApiError::TrustlessWork(m) if m.contains("receiver")), "{err:?}");
        assert_eq!(w.goal_count().await, 0);
    }

    /// M5: the escrow that landed is not the one asked for.
    #[tokio::test]
    async fn deployed_escrow_that_differs_is_not_activated() {
        let w = world().await;
        let (prepared, _) = w.prepare(USDC, 1).await;
        let mut state = w.escrow_for(prepared.goal_id, 0).await;
        state.escrow.roles.dispute_resolver = w.platform.address().into();
        state.escrow.amount = 2 * USDC;
        w.chain().set_escrow(ESCROW, state);
        *w.chain().return_value.lock().expect("lock") = Some(deploy_return(ESCROW));
        w.queue_sent();
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 1)
            .await
            .expect_err("wrong escrow");
        assert!(matches!(err, ApiError::TrustlessWork(_)), "{err:?}");

        let goal = w.goal(prepared.goal_id).await;
        assert_eq!(goal.status, GoalStatus::Draft);
        assert_eq!(goal.escrow_id, None);
        let error = goal.last_error.expect("error stored");
        assert!(error.contains("dispute_resolver") && error.contains("amount"), "{error}");
        let err = w.service.current("ana").await.expect_err("not live");
        assert!(matches!(err, ApiError::GoalNotFound), "{err:?}");
        // The deploy is on-chain: applied, never retried.
        let tx = SqliteGoalRepository::new(w.pool.clone())
            .pending(&prepared.transaction_id)
            .await
            .expect("query")
            .expect("tx");
        assert!(tx.applied_at.is_some());

        // Sending it again (the browser lost the first answer) is a definite
        // "goal not found", never the draft: the API does not show drafts.
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 2)
            .await
            .expect_err("rejected draft");
        assert!(matches!(err, ApiError::GoalNotFound), "{err:?}");
    }

    /// M6: a draft exists only once Trustless Work built its deploy.
    #[tokio::test]
    async fn failed_deploy_request_leaves_no_draft() {
        let w = world().await;
        w.tw().push(Err(TwError::Transport("connection reset".into())));
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("tw down");
        assert!(matches!(err, ApiError::TrustlessWork(_)), "{err:?}");
        assert_eq!(w.goal_count().await, 0);
    }

    /// M6: retries reuse the draft; other drafts are capped per creator;
    /// the worker deletes stale ones.
    #[tokio::test]
    async fn drafts_are_reused_capped_and_cleaned() {
        let w = world().await;
        let (first, _) = w.prepare(USDC, 1).await;
        let calls = w.tw().paths().len();
        let again = w.service.prepare_goal("ana", &goal_request(USDC), NOW + 10).await.expect("retry");
        assert_eq!(again, first, "same draft, same transaction");
        assert_eq!(w.tw().paths().len(), calls, "Trustless Work was not asked again");

        for i in 1..i64::try_from(MAX_RECENT_DRAFTS).expect("n") {
            w.queue_xdr(&w.deploy_tx(10 + i));
            let request = NewGoalRequest {
                title: format!("Meta {i}"),
                ..goal_request(USDC)
            };
            w.service.prepare_goal("ana", &request, NOW + i).await.expect("another draft");
        }
        let request = NewGoalRequest {
            title: "Una más".into(),
            ..goal_request(USDC)
        };
        let err = w.service.prepare_goal("ana", &request, NOW + 20).await.expect_err("capped");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
        assert_eq!(w.goal_count().await, i64::try_from(MAX_RECENT_DRAFTS).expect("n"));

        w.service.tick(NOW + STALE_DRAFT_SECS + 100).await;
        assert_eq!(w.goal_count().await, 0, "stale drafts deleted");
    }

    #[tokio::test]
    async fn contributions_are_checked_and_recorded() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let carol = key(5);

        let view = w.contribute(goal_id, &bob, 6 * USDC, 10).await.expect("bob");
        assert_eq!(view.raised, (6 * USDC).to_string());
        assert_eq!(view.contributors, 1);
        assert_eq!(view.contributions[0].contributor, bob.address());
        let body = &w.tw().calls_to("/escrow/single-release/fund-escrow")[0];
        assert_eq!(body["contractId"], ESCROW);
        assert_eq!(body["amount"].as_f64(), Some(6.0));

        // Over the target: refused before anything is built.
        let calls_before = w.tw().paths().len();
        let err = w.contribute(goal_id, &carol, 5 * USDC, 11).await.expect_err("too much");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
        assert_eq!(w.tw().paths().len(), calls_before, "Trustless Work was not called");
        w.tw().queue.lock().expect("lock").clear();

        let view = w.contribute(goal_id, &carol, 4 * USDC, 12).await.expect("carol");
        assert_eq!(view.raised, (10 * USDC).to_string());
        assert_eq!(view.contributors, 2);

        let err = w.contribute(goal_id, &bob, USDC, 13).await.expect_err("funded");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
    }

    /// M4 (b): a fund or complete transaction expires 10 minutes after it
    /// is prepared, and always before the deadline.
    #[tokio::test]
    async fn fund_and_complete_transactions_expire_soon_and_before_the_deadline() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        let max_time = |prepared: &PreparedTx| time_bounds(&decode_envelope(&prepared.unsigned_xdr).expect("xdr"));
        let ttl = |at: i64| Some((0, u64::try_from(at + WALLET_TX_TTL_SECS).expect("ttl")));
        let before_deadline = Some((0, u64::try_from(DEADLINE - 1).expect("latest")));

        let early = w.prepare_fund(goal_id, &key(4), USDC, 10).await.expect("prepare");
        assert_eq!(max_time(&early), ttl(NOW + 2));
        // The id is the hash of what the wallet signs, expiry included.
        assert_eq!(early.transaction_id, hex(&w.hash(&decode_envelope(&early.unsigned_xdr).expect("xdr"))));
        let late = w.prepare_fund_at(goal_id, &key(5), USDC, 11, DEADLINE - 100).await.expect("prepare");
        assert_eq!(max_time(&late), before_deadline);

        w.tw().queue.lock().expect("lock").clear();
        w.contribute(goal_id, &key(4), USDC, 12).await.expect("funded");
        let complete = w.prepare_complete(goal_id, 20).await;
        assert_eq!(max_time(&complete), ttl(NOW + 4));
    }

    /// The creator's deploy expires 10 minutes after it is prepared, and a
    /// retry gets the same one only while it has 2 minutes left.
    #[tokio::test]
    async fn deploys_expire_soon_and_are_reused_only_with_time_left() {
        let w = world().await;
        let (first, _) = w.prepare(USDC, 1).await;
        let envelope = decode_envelope(&first.unsigned_xdr).expect("xdr");
        assert_eq!(time_bounds(&envelope), Some((0, u64::try_from(NOW + WALLET_TX_TTL_SECS).expect("ttl"))));
        assert_eq!(first.transaction_id, hex(&w.hash(&envelope)));

        let calls = w.tw().paths().len();
        let last_reuse = NOW + WALLET_TX_TTL_SECS - MIN_REUSE_LEFT_SECS;
        let again = w.service.prepare_goal("ana", &goal_request(USDC), last_reuse).await.expect("retry");
        assert_eq!(again, first, "two minutes left: the same deploy");
        assert_eq!(w.tw().paths().len(), calls);

        w.queue_xdr(&w.deploy_tx(2));
        let fresh = w.service.prepare_goal("ana", &goal_request(USDC), last_reuse + 1).await.expect("new one");
        assert_ne!(fresh.transaction_id, first.transaction_id, "under two minutes left: a new deploy");
        assert_eq!(w.tw().paths().len(), calls + 1);
    }

    /// M6: one wallet cannot pile up prepared transactions on a goal.
    #[tokio::test]
    async fn open_fund_transactions_are_capped_per_wallet() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        for seq in 0..i64::try_from(MAX_OPEN_PENDING).expect("n") {
            w.prepare_fund(goal_id, &bob, USDC, 10 + seq).await.expect("prepare");
        }
        let err = w.prepare_fund(goal_id, &bob, USDC, 99).await.expect_err("capped");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
        w.tw().queue.lock().expect("lock").clear();
        w.prepare_fund(goal_id, &key(5), USDC, 100).await.expect("another wallet");
    }

    #[tokio::test]
    async fn fund_xdr_with_another_amount_is_refused() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let wrong = call_envelope(&bob, ESCROW, "fund_escrow", vec![address_arg(bob.address()), i128_arg(9 * USDC)], 10);
        w.queue_xdr(&wrong);
        let request = ContributeRequest {
            contributor: bob.address().into(),
            amount: (USDC).to_string(),
        };
        let err = w.service.prepare_contribution(goal_id, &request, NOW + 2).await.expect_err("amount");
        assert!(matches!(err, ApiError::TrustlessWork(_)), "{err:?}");
    }

    #[tokio::test]
    async fn completion_releases_the_funds() {
        let w = world().await;
        let goal_id = w.active_goal(2 * USDC).await;
        let bob = key(4);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("bob");

        let prepared = w.prepare_complete(goal_id, 20).await;
        let status_body = &w.tw().calls_to("/escrow/single-release/change-milestone-status")[0];
        assert_eq!(status_body["serviceProvider"], w.creator.address());
        assert_eq!(status_body["newEvidence"], "https://youtu.be/review");

        // Submit: send the creator's tx, then approve and release as platform.
        w.queue_sent();
        let approve = w.approve_tx(30);
        w.queue_xdr(&approve);
        w.queue_sent();
        let release = w.release_tx(31);
        w.queue_xdr(&release);
        w.queue_sent();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert_eq!(view.status, "released");
        assert_eq!(view.evidence.as_deref(), Some("https://youtu.be/review"));
        assert_eq!(view.release_tx_hash, Some(hex(&w.platform_hash(&release, NOW + 5))));
        assert_eq!(view.refund_tx_hash, None);

        assert_eq!(w.tw().calls_to("/escrow/single-release/approve-milestone")[0]["approver"], w.platform.address());
        assert_eq!(
            w.tw().calls_to("/escrow/single-release/release-funds")[0]["releaseSigner"],
            w.platform.address()
        );
        // The platform's transactions went out signed by the platform.
        let sent = w.tw().calls_to("/helper/send-transaction");
        // deploy, bob's contribution, the completion, then approve.
        let approve_sent = decode_envelope(sent[3]["signedXdr"].as_str().expect("xdr")).expect("decode");
        let TransactionEnvelope::Tx(e) = &approve_sent else { panic!("v1") };
        assert!(w.platform.verifies(&w.platform_hash(&approve, NOW + 5), e.signatures[0].signature.0.as_slice()));
        // With an expiry of its own.
        let expiry = u64::try_from(NOW + 5 + PLATFORM_TX_TTL_SECS).expect("expiry");
        assert_eq!(time_bounds(&approve_sent), Some((0, expiry)));

        // Submitting again is harmless.
        let again = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 6)
            .await
            .expect("again");
        assert_eq!(again.status, "released");
    }

    /// A1: Trustless Work hands the platform a transaction with the right
    /// source account but another call. The backend must not sign it.
    #[tokio::test]
    async fn platform_never_signs_a_foreign_transaction() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        w.queue_sent();
        // "approve" that actually moves the platform's own USDC elsewhere.
        let theft = with_source_auth(call_envelope(
            &w.platform,
            DEPLOYER,
            "transfer",
            vec![address_arg(w.platform.address()), address_arg(key(9).address()), i128_arg(USDC)],
            30,
        ));
        w.queue_xdr(&theft);
        let sends = w.tw().calls_to("/helper/send-transaction").len();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("the creator's step succeeded");
        assert_eq!(view.status, "completed");
        // Only the creator's completion went out.
        assert_eq!(w.tw().calls_to("/helper/send-transaction").len(), sends + 1);
        let goal = w.goal(goal_id).await;
        let error = goal.last_error.expect("error stored");
        assert!(error.contains("does not sign"), "{error}");
        assert_eq!(goal.approve_tx, None);
    }

    /// M2: the milestone is already approved on-chain (an approve that
    /// landed without being recorded): it is not approved again.
    #[tokio::test]
    async fn an_approved_milestone_is_not_approved_again() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        w.chain().update_escrow(ESCROW, |e| e.escrow.milestones_approved = vec![true]);
        w.queue_sent();
        let release = w.release_tx(31);
        w.queue_xdr(&release);
        w.queue_sent();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert_eq!(view.status, "released");
        assert!(w.tw().calls_to("/escrow/single-release/approve-milestone").is_empty());
    }

    /// M4 (a): a contribution over the target landed on-chain. The release
    /// pays the target and the rest of the escrow goes to the creator too.
    #[tokio::test]
    async fn release_sweeps_what_the_escrow_holds_beyond_the_target() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        w.chain().update_escrow(ESCROW, |e| e.balance += 5);
        w.queue_sent();
        w.queue_xdr(&w.approve_tx(30));
        w.queue_sent();
        w.queue_xdr(&w.release_tx(31));
        w.queue_sent();
        let plan = vec![(w.creator.address().to_string(), 5)];
        w.queue_xdr(&w.dispute_tx(32));
        w.queue_sent();
        w.queue_xdr(&w.resolve_tx(&plan, 33));
        w.queue_sent();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert_eq!(view.status, "released", "{:?}", w.goal(goal_id).await.last_error);
        let resolve = &w.tw().calls_to("/escrow/single-release/resolve-dispute")[0];
        assert_eq!(resolve["distributions"][0]["address"], w.creator.address());
        assert_eq!(resolve["distributions"][0]["amount"].as_f64(), Some(0.000_000_5));
        // The sweep is not shown as a refund.
        assert_eq!(view.refund_tx_hash, None);
    }

    #[tokio::test]
    async fn completion_needs_full_funding() {
        let w = world().await;
        let goal_id = w.active_goal(2 * USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("half");
        let err = w
            .service
            .prepare_completion(goal_id, &CompleteRequest::default(), NOW + 4)
            .await
            .expect_err("half funded");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
    }

    #[tokio::test]
    async fn failed_platform_step_is_retried_by_the_worker() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let complete = call_envelope(
            &w.creator,
            ESCROW,
            "change_milestone_status",
            vec![u32_arg(0), string_arg("completed"), string_arg("completed"), address_arg(w.creator.address())],
            20,
        );
        w.queue_xdr(&complete);
        let prepared = w
            .service
            .prepare_completion(goal_id, &CompleteRequest::default(), NOW + 4)
            .await
            .expect("prepare");
        assert_eq!(
            w.tw().calls_to("/escrow/single-release/change-milestone-status")[0]["newEvidence"],
            DEFAULT_EVIDENCE
        );

        w.queue_sent();
        w.tw().push(Err(TwError::Transport("connection reset".into())));
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("the creator's step succeeded");
        assert_eq!(view.status, "completed");
        let goal = w.goal(goal_id).await;
        assert!(goal.last_error.as_deref().is_some_and(|e| e.contains("connection reset")), "{goal:?}");

        w.queue_xdr(&w.approve_tx(30));
        w.queue_sent();
        w.queue_xdr(&w.release_tx(31));
        w.queue_sent();
        w.service.tick(NOW + 60).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Released);
        assert_eq!(goal.last_error, None);
        assert_eq!(goal.step_failures, 0);
    }

    /// B1: a step Trustless Work keeps refusing is not retried on every
    /// tick: the wait doubles with each failure, up to 10 minutes.
    #[tokio::test]
    async fn failing_platform_steps_back_off() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        w.queue_sent();
        w.tw().push(Err(TwError::Rejected {
            status: 500,
            message: "boom".into(),
        }));
        let failed_at = NOW + 5;
        w.service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), failed_at)
            .await
            .expect("the creator's step succeeded");
        assert_eq!(w.goal(goal_id).await.step_failures, 1);
        let approvals = || w.tw().calls_to("/escrow/single-release/approve-milestone").len();
        assert_eq!(approvals(), 1);

        // Within the first wait: not asked again.
        w.service.tick(failed_at + STEP_RETRY_MIN_SECS - 1).await;
        assert_eq!(approvals(), 1, "backing off");
        // After it: asked again, fails again, and the wait doubles.
        w.tw().push(Err(TwError::Rejected {
            status: 500,
            message: "boom".into(),
        }));
        let second = failed_at + STEP_RETRY_MIN_SECS;
        w.service.tick(second).await;
        assert_eq!(approvals(), 2);
        assert_eq!(w.goal(goal_id).await.step_failures, 2);
        w.service.tick(second + 2 * STEP_RETRY_MIN_SECS - 1).await;
        assert_eq!(approvals(), 2, "the second wait is twice as long");

        w.queue_xdr(&w.approve_tx(30));
        w.queue_sent();
        w.queue_xdr(&w.release_tx(31));
        w.queue_sent();
        w.service.tick(second + 2 * STEP_RETRY_MIN_SECS).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Released, "{goal:?}");
        assert_eq!(goal.step_failures, 0);
    }

    #[test]
    fn retry_delay_doubles_up_to_ten_minutes() {
        assert_eq!(retry_delay(0), 20);
        assert_eq!(retry_delay(1), 40);
        assert_eq!(retry_delay(4), 320);
        assert_eq!(retry_delay(5), STEP_RETRY_MAX_SECS);
        assert_eq!(retry_delay(1_000), STEP_RETRY_MAX_SECS);
        assert_eq!(retry_delay(-3), 20);
    }

    /// M3: the approve was sent but its confirmation was lost. The next
    /// attempt finds it landed and records it, without a second approve.
    #[tokio::test]
    async fn a_platform_step_that_landed_late_is_recorded_not_repeated() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        let approve = w.approve_tx(30);
        let approve_hash = w.platform_hash(&approve, NOW + 5);
        // Before sending, two polls: not there yet. Then it shows up.
        w.chain().script(
            approve_hash,
            vec![TxStatus::NotFound, TxStatus::NotFound, TxStatus::NotFound, TxStatus::Success { return_value: None }],
        );
        w.queue_sent();
        w.queue_xdr(&approve);
        w.queue_sent();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert_eq!(view.status, "completed");
        let goal = w.goal(goal_id).await;
        assert!(goal.last_error.as_deref().is_some_and(|e| e.contains("not confirmed")), "{goal:?}");

        w.queue_xdr(&w.release_tx(31));
        w.queue_sent();
        w.service.tick(NOW + 30).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Released, "{goal:?}");
        assert_eq!(goal.approve_tx, Some(hex(&approve_hash)));
        assert_eq!(w.tw().calls_to("/escrow/single-release/approve-milestone").len(), 1, "approved once");
    }

    /// B8: a stored approve the RPC does not show yet, while the escrow
    /// already shows the milestone approved: the goal moves on without
    /// sending that approve again, and without recording it (it may still
    /// fail on-chain).
    #[tokio::test]
    async fn a_stored_step_the_escrow_shows_done_is_not_sent_again() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        let approve = w.approve_tx(30);
        let approve_hash = w.platform_hash(&approve, NOW + 5);
        w.chain().script(approve_hash, vec![TxStatus::NotFound]);
        w.queue_sent();
        w.queue_xdr(&approve);
        w.queue_sent();
        w.service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert!(w.goal(goal_id).await.last_error.is_some(), "the approve did not confirm");
        let sent_approve = || {
            w.tw()
                .calls_to("/helper/send-transaction")
                .iter()
                .filter(|body| {
                    let xdr = body["signedXdr"].as_str().expect("xdr");
                    w.hash(&decode_envelope(xdr).expect("decode")) == approve_hash
                })
                .count()
        };
        assert_eq!(sent_approve(), 1);

        // The approve landed (the RPC still lags); the escrow shows it.
        w.chain().update_escrow(ESCROW, |e| e.escrow.milestones_approved = vec![true]);
        w.queue_xdr(&w.release_tx(31));
        w.queue_sent();
        w.service.tick(NOW + 30).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Released, "{goal:?}");
        assert_eq!(goal.approve_tx, None, "not on the RPC, so not recorded");
        assert_eq!(goal.last_error, None);
        assert_eq!(sent_approve(), 1, "not sent again");
    }

    /// B2: a stored release the RPC does not show while the escrow shows
    /// the funds released. The goal is released (no retry, no backoff) but
    /// its release hash stays empty: that transaction may still fail, and
    /// the API must never point at a failed one.
    #[tokio::test]
    async fn an_unconfirmed_release_the_escrow_shows_done_is_not_recorded() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        let release = w.release_tx(31);
        let release_hash = w.platform_hash(&release, NOW + 5);
        w.chain().script(release_hash, vec![TxStatus::NotFound]);
        w.queue_sent();
        w.queue_xdr(&w.approve_tx(30));
        w.queue_sent();
        w.queue_xdr(&release);
        w.queue_sent();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("submit");
        assert_eq!(view.status, "completed");
        assert!(w.goal(goal_id).await.last_error.is_some(), "the release did not confirm");
        let releases = w.tw().calls_to("/escrow/single-release/release-funds").len();

        // The release landed (the RPC still lags); the escrow shows it.
        w.chain().update_escrow(ESCROW, |e| {
            e.escrow.milestones_approved = vec![true];
            e.escrow.flags.released = true;
            e.balance = 0;
        });
        w.service.tick(NOW + 30).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Released, "{goal:?}");
        assert_eq!(goal.release_tx, None, "not on the RPC, so not recorded");
        assert_eq!((goal.last_error.as_deref(), goal.step_failures), (None, 0));
        assert_eq!(w.service.by_id(goal_id).await.expect("view").release_tx_hash, None);
        assert_eq!(w.tw().calls_to("/escrow/single-release/release-funds").len(), releases, "no new release");
    }

    #[tokio::test]
    async fn expired_goals_refund_every_contributor() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let carol = key(5);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("bob");
        w.contribute(goal_id, &carol, USDC, 11).await.expect("carol");
        w.contribute(goal_id, &bob, USDC, 12).await.expect("bob again");

        // Before the deadline (and its grace) nothing happens.
        w.service.tick(EXPIRES - 1).await;
        assert_eq!(w.goal(goal_id).await.status, GoalStatus::Active);

        let mut plan = vec![(bob.address().to_string(), 3 * USDC), (carol.address().to_string(), USDC)];
        plan.sort();
        let dispute = w.dispute_tx(40);
        w.queue_xdr(&dispute);
        w.queue_sent();
        let resolve = w.resolve_tx(&plan, 41);
        w.queue_xdr(&resolve);
        w.queue_sent();
        w.service.tick(EXPIRES).await;

        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        assert_eq!(goal.resolve_tx, Some(hex(&w.platform_hash(&resolve, EXPIRES))));
        assert_eq!(w.tw().calls_to("/escrow/single-release/dispute-escrow")[0]["signer"], w.platform.address());
        let resolve_body = &w.tw().calls_to("/escrow/single-release/resolve-dispute")[0];
        assert_eq!(resolve_body["disputeResolver"], w.resolver.address());
        let mut expected = vec![(bob.address().to_string(), 3.0), (carol.address().to_string(), 1.0)];
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        let got: Vec<(String, f64)> = resolve_body["distributions"]
            .as_array()
            .expect("array")
            .iter()
            .map(|d| (d["address"].as_str().expect("address").to_string(), d["amount"].as_f64().expect("amount")))
            .collect();
        assert_eq!(got, expected);
        assert_eq!(
            w.service.by_id(goal_id).await.expect("view").refund_tx_hash,
            Some(hex(&w.platform_hash(&resolve, EXPIRES)))
        );

        // A refunded goal takes nothing more.
        let err = w.contribute(goal_id, &bob, USDC, 13).await.expect_err("closed");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
        w.tw().queue.lock().expect("lock").clear();
        // And the creator can start a new one.
        w.queue_xdr(&w.deploy_tx(50));
        let next = NewGoalRequest {
            deadline: DEADLINE + 3600,
            ..goal_request(USDC)
        };
        w.service
            .prepare_goal("ana", &next, DEADLINE + 10)
            .await
            .expect("new goal after refund");
    }

    /// M1: the escrow holds more than the recorded contributions (USDC sent
    /// to it directly): the excess goes to the creator and resolve works.
    #[tokio::test]
    async fn refund_pays_the_escrows_excess_to_the_creator() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("bob");
        w.chain().update_escrow(ESCROW, |e| e.balance += 7);
        let mut plan = vec![(bob.address().to_string(), 2 * USDC), (w.creator.address().to_string(), 7)];
        plan.sort();
        w.queue_xdr(&w.dispute_tx(40));
        w.queue_sent();
        w.queue_xdr(&w.resolve_tx(&plan, 41));
        w.queue_sent();
        w.service.tick(EXPIRES).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        let body = &w.tw().calls_to("/escrow/single-release/resolve-dispute")[0];
        let creator_entry = body["distributions"]
            .as_array()
            .expect("array")
            .iter()
            .find(|d| d["address"] == w.creator.address())
            .expect("creator paid the excess")
            .clone();
        assert_eq!(creator_entry["amount"].as_f64(), Some(0.000_000_7));
    }

    /// M1: the escrow holds less than what was recorded: nothing is sent and
    /// the goal keeps the error for a person to look at.
    #[tokio::test]
    async fn refund_stops_when_the_escrow_holds_less_than_recorded() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        w.contribute(goal_id, &key(4), 2 * USDC, 10).await.expect("bob");
        w.chain().update_escrow(ESCROW, |e| e.balance -= 1);
        w.queue_xdr(&w.dispute_tx(40));
        w.queue_sent();
        w.service.tick(EXPIRES).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunding);
        assert!(goal.last_error.as_deref().is_some_and(|e| e.contains("holds")), "{goal:?}");
        assert!(w.tw().calls_to("/escrow/single-release/resolve-dispute").is_empty());
    }

    /// M2: the creator opened the dispute first (any role but the resolver
    /// can). The platform does not try to open it again.
    #[tokio::test]
    async fn a_dispute_the_creator_opened_is_not_opened_again() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("bob");
        w.chain().update_escrow(ESCROW, |e| e.escrow.flags.disputed = true);
        let plan = vec![(bob.address().to_string(), 2 * USDC)];
        w.queue_xdr(&w.resolve_tx(&plan, 41));
        w.queue_sent();
        w.service.tick(EXPIRES).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        assert!(w.tw().calls_to("/escrow/single-release/dispute-escrow").is_empty());
    }

    #[tokio::test]
    async fn expired_goal_without_contributions_needs_no_transaction() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        let calls = w.tw().paths().len();
        w.service.tick(EXPIRES + 1).await;
        assert_eq!(w.goal(goal_id).await.status, GoalStatus::Expired);
        assert_eq!(w.tw().paths().len(), calls);
    }

    /// M4 (a): a contribution signed before the deadline is not on the RPC
    /// when the deadline passes. The goal waits for it instead of expiring
    /// (or treating its USDC as the creator's), then refunds it.
    #[tokio::test]
    async fn expiry_waits_for_a_contribution_still_on_its_way() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund_at(goal_id, &bob, USDC, 10, DEADLINE - 100).await.expect("prepare");
        // The wallet sent it itself; it landed but the RPC does not show it yet.
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::NotFound]);
        w.chain().update_escrow(ESCROW, |e| e.balance += USDC);
        let calls = w.tw().paths().len();
        w.service.tick(EXPIRES).await;
        assert_eq!(w.goal(goal_id).await.status, GoalStatus::Active, "waiting for the open contribution");
        assert_eq!(w.tw().paths().len(), calls, "nothing disputed or resolved");

        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::Success { return_value: None }]);
        let plan = vec![(bob.address().to_string(), USDC)];
        w.queue_xdr(&w.dispute_tx(40));
        w.queue_sent();
        w.queue_xdr(&w.resolve_tx(&plan, 41));
        w.queue_sent();
        w.service.tick(EXPIRES + 20).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        let body = &w.tw().calls_to("/escrow/single-release/resolve-dispute")[0];
        assert_eq!(body["distributions"].as_array().map(Vec::len), Some(1));
        assert_eq!(body["distributions"][0]["address"], bob.address(), "back to bob, not to the creator");
    }

    /// M4 (a): a contribution that lands on a goal already expired is
    /// recorded and the goal refunds it.
    #[tokio::test]
    async fn a_contribution_landing_after_expiry_is_refunded() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund_at(goal_id, &bob, USDC, 10, DEADLINE - 100).await.expect("prepare");
        sqlx::query("UPDATE goals SET status = 'expired' WHERE id = ?")
            .bind(goal_id)
            .execute(&w.pool)
            .await
            .expect("expired");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::Success { return_value: None }]);
        w.chain().update_escrow(ESCROW, |e| e.balance += USDC);
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), EXPIRES + 5)
            .await
            .expect("recorded");
        assert_eq!(view.status, "refunding");
        assert_eq!(view.raised, USDC.to_string());
    }

    /// B2: an expired goal with a contribution recorded and another one still
    /// open does not refund yet: the open one would count as the creator's
    /// excess.
    #[tokio::test]
    async fn refund_waits_while_a_fund_transaction_is_open() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let carol = key(5);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("bob");
        let open = w.prepare_fund_at(goal_id, &carol, USDC, 11, DEADLINE - 100).await.expect("prepare");
        w.chain().script(w.prepared_hash(&open), vec![TxStatus::NotFound]);
        w.chain().update_escrow(ESCROW, |e| e.balance += USDC);
        let mut plan = vec![(bob.address().to_string(), 2 * USDC), (carol.address().to_string(), USDC)];
        plan.sort();
        w.queue_xdr(&w.dispute_tx(40));
        w.queue_sent();
        w.queue_xdr(&w.resolve_tx(&plan, 41));
        w.queue_sent();

        w.service.tick(EXPIRES).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunding);
        assert_eq!(goal.last_error, None, "waiting is not a failure");
        assert!(w.tw().calls_to("/escrow/single-release/dispute-escrow").is_empty(), "nothing sent yet");

        // Carol's contribution shows up: recorded, then everyone is refunded.
        w.chain().script(w.prepared_hash(&open), vec![TxStatus::Success { return_value: None }]);
        w.service.tick(EXPIRES + 20).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        let body = &w.tw().calls_to("/escrow/single-release/resolve-dispute")[0];
        let creator_paid = body["distributions"]
            .as_array()
            .expect("array")
            .iter()
            .any(|d| d["address"] == w.creator.address());
        assert!(!creator_paid, "carol's USDC went back to carol: {body}");
    }

    /// M4 (c): the wallet sent the fund transaction to the network on its own
    /// and never came back. The worker records it before expiring the goal.
    #[tokio::test]
    async fn worker_records_contributions_sent_outside_the_api() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::Success { return_value: None }]);
        w.chain().update_escrow(ESCROW, |e| e.balance += USDC);
        // An abandoned one that never landed is forgotten once it expired.
        let abandoned = w.prepare_fund(goal_id, &key(5), USDC, 11).await.expect("prepare");
        w.chain().script(w.prepared_hash(&abandoned), vec![TxStatus::NotFound]);

        // Before the abandoned one's latest time plus the grace: recorded
        // bob's, kept the abandoned one (the RPC may show it late).
        let abandoned_max = NOW + 2 + WALLET_TX_TTL_SECS;
        w.service.tick(abandoned_max + LANDING_GRACE_SECS).await;
        assert_eq!(w.service.by_id(goal_id).await.expect("view").raised, USDC.to_string());
        let repo = SqliteGoalRepository::new(w.pool.clone());
        assert!(repo.pending(&abandoned.transaction_id).await.expect("query").is_some());

        let plan = vec![(bob.address().to_string(), USDC)];
        w.queue_xdr(&w.dispute_tx(40));
        w.queue_sent();
        w.queue_xdr(&w.resolve_tx(&plan, 41));
        w.queue_sent();
        w.service.tick(EXPIRES).await;
        let goal = w.goal(goal_id).await;
        assert_eq!(goal.status, GoalStatus::Refunded, "{goal:?}");
        assert_eq!(repo.pending(&abandoned.transaction_id).await.expect("query"), None);
        assert!(repo.open_wallet_txs().await.expect("open").is_empty());
    }

    /// B3: the creator's wallet sent the deploy itself and never came back.
    /// The worker finds it on the RPC and activates the goal instead of
    /// deleting the draft of an escrow that exists.
    #[tokio::test]
    async fn worker_activates_a_deploy_that_landed_without_coming_back() {
        let w = world().await;
        let (prepared, _) = w.prepare(USDC, 1).await;
        let state = w.escrow_for(prepared.goal_id, 0).await;
        w.chain().set_escrow(ESCROW, state);
        w.chain().script(
            w.prepared_hash(&prepared),
            vec![TxStatus::Success {
                return_value: Some(deploy_return(ESCROW)),
            }],
        );
        // After the deploy's latest time, before the goal's deadline.
        w.service.tick(NOW + WALLET_TX_TTL_SECS + LANDING_GRACE_SECS + 100).await;
        let goal = w.goal(prepared.goal_id).await;
        assert_eq!(goal.status, GoalStatus::Active, "{goal:?}");
        assert_eq!(goal.escrow_id.as_deref(), Some(ESCROW));
    }

    /// B3: a deploy that lands while the creator already has a live goal is
    /// kept on its draft, with the reason, and never checked again.
    #[tokio::test]
    async fn a_deploy_landing_next_to_a_live_goal_is_kept_as_a_rejected_draft() {
        let w = world().await;
        w.queue_xdr(&w.deploy_tx(50));
        let other = NewGoalRequest {
            title: "Otra meta".into(),
            ..goal_request(USDC)
        };
        let stray = w.service.prepare_goal("ana", &other, NOW).await.expect("draft");
        w.active_goal(USDC).await;
        let stray_escrow = DEPLOYER;
        let state = w.escrow_for(stray.goal_id, 0).await;
        w.chain().set_escrow(stray_escrow, state);
        let stray_hash = w.prepared_hash(&stray);
        w.chain().script(
            stray_hash,
            vec![TxStatus::Success {
                return_value: Some(deploy_return(stray_escrow)),
            }],
        );
        w.service.tick(NOW + 60).await;
        let draft = w.goal(stray.goal_id).await;
        assert_eq!(draft.status, GoalStatus::Draft);
        assert!(draft.last_error.as_deref().is_some_and(|e| e.contains("live goal")), "{draft:?}");
        let asked = || w.chain().seen.lock().expect("lock").iter().filter(|h| **h == stray_hash).count();
        let before = asked();
        w.service.tick(NOW + 80).await;
        assert_eq!(asked(), before, "never checked again");

        // The wallet that signed it sends it again: a definite "goal not
        // found", never the draft the API does not show.
        let err = w
            .service
            .submit(&stray.transaction_id, &w.sign_prepared(&w.creator, &stray), NOW + 90)
            .await
            .expect_err("rejected draft");
        assert!(matches!(err, ApiError::GoalNotFound), "{err:?}");
    }

    /// B3: a deploy that never shows up is forgotten once its latest time
    /// plus the grace passed, and only then its draft is deleted.
    #[tokio::test]
    async fn a_deploy_that_never_landed_is_forgotten_after_its_latest_time() {
        let w = world().await;
        let (prepared, _) = w.prepare(USDC, 1).await;
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::NotFound]);
        let repo = SqliteGoalRepository::new(w.pool.clone());
        let dead_after = NOW + WALLET_TX_TTL_SECS + LANDING_GRACE_SECS;
        w.service.tick(dead_after).await;
        assert!(repo.pending(&prepared.transaction_id).await.expect("query").is_some(), "may still show up");
        w.service.tick(dead_after + 1).await;
        assert_eq!(repo.pending(&prepared.transaction_id).await.expect("query"), None);
        assert_eq!(w.goal_count().await, 1, "the draft waits for its age limit");
        w.service.tick(NOW + STALE_DRAFT_SECS + 1).await;
        assert_eq!(w.goal_count().await, 0);
    }

    /// B5: a completion that lands after the goal moved on is applied once.
    #[tokio::test]
    async fn a_completion_landing_late_is_marked_applied() {
        let w = world().await;
        let goal_id = w.active_goal(USDC).await;
        w.contribute(goal_id, &key(4), USDC, 10).await.expect("funded");
        let prepared = w.prepare_complete(goal_id, 20).await;
        sqlx::query("UPDATE goals SET status = 'refunding' WHERE id = ?")
            .bind(goal_id)
            .execute(&w.pool)
            .await
            .expect("move on");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::Success { return_value: None }]);
        w.service
            .submit(&prepared.transaction_id, &w.sign_prepared(&w.creator, &prepared), NOW + 5)
            .await
            .expect("landed late");
        let tx = SqliteGoalRepository::new(w.pool.clone())
            .pending(&prepared.transaction_id)
            .await
            .expect("query")
            .expect("tx");
        assert!(tx.applied_at.is_some());
    }

    /// B2: what Trustless Work says stays in the log.
    #[tokio::test]
    async fn trustless_work_refusals_are_not_echoed() {
        let w = world().await;
        w.tw().push(Err(TwError::Rejected {
            status: 400,
            message: "internal detail: firestore path /escrows/x".into(),
        }));
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("refused");
        assert!(matches!(&err, ApiError::InvalidGoal(m) if !m.contains("firestore")), "{err:?}");
        w.tw().push(Err(TwError::Rejected {
            status: 401,
            message: "Unauthorized key abc".into(),
        }));
        let err = w.service.prepare_goal("ana", &goal_request(USDC), NOW).await.expect_err("key");
        assert!(matches!(&err, ApiError::TrustlessWork(m) if !m.contains("abc")), "{err:?}");
    }

    #[tokio::test]
    async fn already_landed_transactions_are_recorded_without_resending() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::Success { return_value: None }]);
        let sends = w.tw().calls_to("/helper/send-transaction").len();
        let view = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), NOW + 3)
            .await
            .expect("recorded");
        assert_eq!(view.raised, USDC.to_string());
        assert_eq!(w.tw().calls_to("/helper/send-transaction").len(), sends, "not sent again");
    }

    #[tokio::test]
    async fn failed_and_unconfirmed_transactions_record_nothing() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);

        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::NotFound, TxStatus::Failed]);
        w.queue_sent();
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), NOW + 3)
            .await
            .expect_err("failed");
        assert!(matches!(err, ApiError::TransactionFailed(_)), "{err:?}");

        let prepared = w.prepare_fund(goal_id, &bob, USDC, 11).await.expect("prepare");
        w.chain().script(w.prepared_hash(&prepared), vec![TxStatus::NotFound]);
        w.queue_sent();
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), NOW + 3)
            .await
            .expect_err("unconfirmed");
        assert!(matches!(err, ApiError::Chain(_)), "{err:?}");

        assert_eq!(w.service.by_id(goal_id).await.expect("goal").raised, "0");
    }

    #[tokio::test]
    async fn contributions_after_the_deadline_are_not_sent() {
        let w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), DEADLINE)
            .await
            .expect_err("late");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
        assert!(w.tw().calls_to("/helper/send-transaction").len() == 1, "only the deploy was sent");
    }

    /// B1: the request arrived before the deadline but waited for the lock
    /// past it. The deadline is checked with the time after the wait.
    #[tokio::test]
    async fn the_deadline_is_checked_after_waiting_for_the_lock() {
        let mut w = world().await;
        let goal_id = w.active_goal(10 * USDC).await;
        let bob = key(4);
        let prepared = w.prepare_fund(goal_id, &bob, USDC, 10).await.expect("prepare");
        w.service.clock = || DEADLINE;
        let err = w
            .service
            .submit(&prepared.transaction_id, &w.sign_prepared(&bob, &prepared), NOW + 3)
            .await
            .expect_err("deadline passed while waiting");
        assert!(matches!(err, ApiError::GoalConflict(_)), "{err:?}");
    }

    #[test]
    fn usdc_text_has_two_decimals() {
        assert_eq!(usdc_text(25_000_000), "2.50");
        assert_eq!(usdc_text(100_000), "0.01");
        assert_eq!(usdc_text(0), "0.00");
    }

    /// A goal already marked `completed` before its deadline must still release
    /// even if the release step runs after the deadline has passed (never
    /// expired or refunded).
    #[tokio::test]
    async fn completed_goal_still_releases_after_deadline_passed() {
        let w = world().await;
        let goal_id = w.active_goal(2 * USDC).await;
        let bob = key(4);
        w.contribute(goal_id, &bob, 2 * USDC, 10).await.expect("contribute");

        // Creator marks completed before deadline; approve succeeds, then release fails.
        let complete = w.prepare_complete(goal_id, 11).await;
        w.chain().script(w.prepared_hash(&complete), vec![TxStatus::NotFound, TxStatus::Success { return_value: None }]);
        w.queue_sent();
        w.chain().set_escrow(ESCROW, w.escrow_for(goal_id, 2 * USDC).await);
        let approve = w.approve_tx(20);
        w.queue_xdr(&approve);
        w.queue_sent();
        w.chain().script(w.platform_hash(&approve, NOW + 5), vec![TxStatus::NotFound, TxStatus::Success { return_value: None }]);
        // Release fails on the initial submit (simulating the previous fee-address bug).
        w.tw().push(Err(TwError::Transport("refused before fix".into())));
        let view = w
            .service
            .submit(&complete.transaction_id, &w.sign_prepared(&w.creator, &complete), NOW + 5)
            .await
            .expect("submit complete");
        assert_eq!(view.status, "completed");

        // Now the deadline has passed (and the retry backoff is over): the worker
        // must NOT expire the completed goal, and must finish releasing it.
        let after_deadline = EXPIRES + STEP_RETRY_MAX_SECS + 10;
        let mut escrow = w.escrow_for(goal_id, 2 * USDC).await;
        escrow.escrow.milestones_approved = vec![true];
        w.chain().set_escrow(ESCROW, escrow);
        let release = w.release_tx(21);
        w.queue_xdr(&release);
        w.queue_sent();
        w.chain().script(
            w.platform_hash(&release, after_deadline),
            vec![TxStatus::NotFound, TxStatus::Success { return_value: None }],
        );

        w.service.tick(after_deadline).await;

        let final_goal = w.service.by_id(goal_id).await.expect("goal");
        assert_eq!(final_goal.status, "released");
        assert!(final_goal.release_tx_hash.is_some());
        assert!(final_goal.refund_tx_hash.is_none());
    }
}
