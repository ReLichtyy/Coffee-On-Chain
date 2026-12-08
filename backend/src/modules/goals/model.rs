//! Goal data: states, limits, request validation and the JSON the API returns.
//!
//! Amounts are i128 token units (USDC has 7 decimals), as decimal strings in
//! JSON like the rest of the API. Times are unix seconds.

use serde::{Deserialize, Serialize};

use crate::error::ApiError;
use crate::modules::creators::profile::is_format_char;

/// One USDC in token units.
pub const USDC_UNIT: i128 = 10_000_000;
/// Amounts people send must be whole cents (the API keeps them readable;
/// every amount the backend sends to Trustless Work is exact anyway, see
/// [`usdc_number`]).
pub const CENT: i128 = USDC_UNIT / 100;
/// Asset code of the goals' token, with `USDC_ISSUER` as issuer.
pub const USDC_CODE: &str = "USDC";
pub const TARGET_MIN: i128 = USDC_UNIT;
pub const TARGET_MAX: i128 = 100_000 * USDC_UNIT;
pub const TITLE_MAX: usize = 80;
pub const DESCRIPTION_MAX: usize = 280;
pub const EVIDENCE_MAX: usize = 500;
/// Shortest goal: two minutes, so the demo can show a refund live.
pub const MIN_DURATION_SECS: i64 = 2 * 60;
pub const MAX_DURATION_SECS: i64 = 90 * 24 * 60 * 60;
/// Addresses one `resolve_dispute` can pay (`MAX_DISTRIBUTIONS` in the
/// Trustless Work contract). The refund pays everyone in that one call.
pub const MAX_DISTRIBUTIONS: usize = 50;
/// Distinct contributors per goal: one distribution is kept for the creator,
/// who receives whatever the escrow holds beyond the recorded contributions
/// (see [`refund_plan`]).
pub const MAX_CONTRIBUTORS: usize = MAX_DISTRIBUTIONS - 1;
/// Contributions listed in a goal's JSON (newest first). Totals count all.
pub const CONTRIBUTIONS_LISTED: usize = 50;

/// Lifecycle of a goal. Transitions (see [`GoalStatus::can_become`]):
///
/// ```text
/// draft -> active -> completed -> released
///                 -> refunding -> refunded
///                 -> expired -> refunding   (a contribution landed late)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalStatus {
    /// Escrow deploy prepared for the creator to sign; not on-chain yet.
    Draft,
    /// Escrow deployed; takes contributions until the deadline.
    Active,
    /// Fully funded and marked done by the creator; the platform approves
    /// and releases.
    Completed,
    /// Funds released to the creator.
    Released,
    /// Deadline passed without completion; the platform disputes and refunds.
    Refunding,
    /// Contributions returned to their contributors.
    Refunded,
    /// Deadline passed with nothing contributed. Moves to refunding if a
    /// contribution that was already on its way lands afterwards.
    Expired,
}

impl GoalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Released => "released",
            Self::Refunding => "refunding",
            Self::Refunded => "refunded",
            Self::Expired => "expired",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "draft" => Self::Draft,
            "active" => Self::Active,
            "completed" => Self::Completed,
            "released" => Self::Released,
            "refunding" => Self::Refunding,
            "refunded" => Self::Refunded,
            "expired" => Self::Expired,
            _ => return None,
        })
    }

    /// Whether a goal in this state may move to `next`.
    pub fn can_become(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Draft, Self::Active)
                | (Self::Active, Self::Completed | Self::Refunding | Self::Expired)
                | (Self::Completed, Self::Released)
                | (Self::Refunding, Self::Refunded)
                | (Self::Expired, Self::Refunding)
        )
    }
}

/// A stored goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    pub id: i64,
    pub handle: String,
    pub creator: String,
    pub title: String,
    pub description: String,
    pub target: i128,
    pub deadline: i64,
    pub status: GoalStatus,
    /// Sent to Trustless Work with the deploy; `None` for goals prepared
    /// before it was stored.
    pub engagement_id: Option<String>,
    pub escrow_id: Option<String>,
    pub evidence: Option<String>,
    pub deploy_tx: Option<String>,
    pub complete_tx: Option<String>,
    pub approve_tx: Option<String>,
    pub release_tx: Option<String>,
    pub dispute_tx: Option<String>,
    pub resolve_tx: Option<String>,
    pub last_error: Option<String>,
    /// Consecutive failures of the goal's platform steps; sets how long the
    /// worker waits before the next attempt.
    pub step_failures: i64,
    pub created_at: i64,
}

/// A validated new goal, ready to store as a draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGoal {
    pub handle: String,
    pub creator: String,
    pub title: String,
    pub description: String,
    pub target: i128,
    pub deadline: i64,
}

/// A confirmed contribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contribution {
    pub tx_hash: String,
    pub contributor: String,
    pub amount: i128,
    pub created_at: i64,
}

/// What a prepared transaction does once signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxKind {
    /// Creator deploys the goal's escrow.
    Deploy,
    /// Contributor funds the escrow.
    Fund,
    /// Creator marks the milestone completed.
    Complete,
}

impl TxKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deploy => "deploy",
            Self::Fund => "fund",
            Self::Complete => "complete",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "deploy" => Self::Deploy,
            "fund" => Self::Fund,
            "complete" => Self::Complete,
            _ => return None,
        })
    }
}

/// A transaction prepared for a wallet to sign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTx {
    /// The transaction hash (hex): unique per transaction.
    pub id: String,
    pub goal_id: i64,
    pub kind: TxKind,
    pub signer: String,
    /// Fund only.
    pub amount: Option<i128>,
    /// Complete only.
    pub evidence: Option<String>,
    pub unsigned_xdr: String,
    pub tx_hash: String,
    pub applied_at: Option<i64>,
    pub created_at: i64,
}

/// Platform steps, each recorded with its transaction hash once confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Approve,
    Release,
    Dispute,
    Resolve,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Release => "release",
            Self::Dispute => "dispute",
            Self::Resolve => "resolve",
        }
    }
}

/// A platform transaction stored signed before it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepTx {
    pub tx_hash: String,
    pub signed_xdr: String,
}

// ------------------------------------------------------------------ requests

/// Body of `POST /api/creators/{handle}/goal`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewGoalRequest {
    pub title: String,
    /// What the creator promises in exchange (the escrow's milestone).
    pub description: String,
    /// Token units, decimal string, whole cents.
    pub target: String,
    /// Unix seconds.
    pub deadline: i64,
}

impl NewGoalRequest {
    /// Trims and checks every field against the limits, relative to `now`.
    pub fn validate(&self, now: i64) -> Result<(String, String, i128, i64), ApiError> {
        let title = self.title.trim().to_string();
        check_text("title", &title, TITLE_MAX, false)?;
        let description = self.description.trim().to_string();
        check_text("description", &description, DESCRIPTION_MAX, true)?;
        let target = parse_amount("target", &self.target)?;
        if !(TARGET_MIN..=TARGET_MAX).contains(&target) {
            return Err(invalid(format!(
                "target must be between {} and {} USDC",
                TARGET_MIN / USDC_UNIT,
                TARGET_MAX / USDC_UNIT
            )));
        }
        // i128: no overflow for any i64 pair.
        let duration = i128::from(self.deadline) - i128::from(now);
        if duration < i128::from(MIN_DURATION_SECS) {
            return Err(invalid(format!(
                "deadline must be at least {MIN_DURATION_SECS} seconds from now ({now})"
            )));
        }
        if duration > i128::from(MAX_DURATION_SECS) {
            return Err(invalid(format!("deadline must be at most {} days from now", MAX_DURATION_SECS / 86_400)));
        }
        Ok((title, description, target, self.deadline))
    }
}

/// Body of `POST /api/goals/{id}/contribute`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContributeRequest {
    /// `G...` wallet that signs and pays.
    pub contributor: String,
    /// Token units, decimal string, whole cents.
    pub amount: String,
}

/// Body of `POST /api/goals/{id}/complete`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompleteRequest {
    /// Proof of delivery (for example a link). Goes on-chain, public.
    #[serde(default)]
    pub evidence: Option<String>,
}

impl CompleteRequest {
    /// Trimmed evidence, `None` when empty.
    pub fn evidence(&self) -> Result<Option<String>, ApiError> {
        let Some(evidence) = self.evidence.as_deref().map(str::trim).filter(|e| !e.is_empty()) else {
            return Ok(None);
        };
        check_text("evidence", evidence, EVIDENCE_MAX, false)?;
        Ok(Some(evidence.to_string()))
    }
}

/// Body of `POST /api/goal-transactions/{id}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmitRequest {
    /// The prepared transaction, signed by the wallet (base64 XDR).
    pub signed_xdr: String,
}

/// Parses a positive amount in token units that is a whole number of cents.
pub fn parse_amount(field: &str, raw: &str) -> Result<i128, ApiError> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 20 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(format!("{field} must be a positive whole number of token units (7 decimals)")));
    }
    let value: i128 = raw
        .parse()
        .map_err(|_| invalid(format!("{field} is not a number")))?;
    if value <= 0 {
        return Err(invalid(format!("{field} must be greater than zero")));
    }
    if value % CENT != 0 {
        return Err(invalid(format!("{field} must be a whole number of cents ({CENT} units)")));
    }
    Ok(value)
}

/// Most significant digits [`usdc_number`] writes. Up to 15, a decimal
/// survives the trip through an f64 (what JSON numbers are) unchanged.
const EXACT_DIGITS: usize = 15;

/// Amount as the Trustless Work API takes it: a JSON number of USDC, with up
/// to 7 decimals (one token unit). The number is written from the exact
/// decimal, so its JSON text is exactly `units / 10^7`; `None` for amounts
/// that are not positive or have more digits than an f64 keeps.
pub fn usdc_number(units: i128) -> Option<serde_json::Number> {
    if units <= 0 {
        return None;
    }
    let whole = units / USDC_UNIT;
    let fraction = units % USDC_UNIT;
    let mut text = format!("{whole}.{fraction:07}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.push('0');
    }
    let digits = text.trim_start_matches(['0', '.']).chars().filter(char::is_ascii_digit).count();
    if digits > EXACT_DIGITS {
        return None;
    }
    let number: serde_json::Number = text.parse().ok()?;
    // Guard the claim above: back at 7 decimals it is the same amount.
    let back = format!("{:.7}", number.as_f64()?);
    (back == format!("{whole}.{fraction:07}")).then_some(number)
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::InvalidGoal(message.into())
}

fn check_text(field: &str, value: &str, max: usize, multiline: bool) -> Result<(), ApiError> {
    if value.is_empty() {
        return Err(invalid(format!("{field} is required")));
    }
    let len = value.chars().count();
    if len > max {
        return Err(invalid(format!("{field} has {len} characters (at most {max})")));
    }
    if value.chars().any(|c| c.is_control() && !(multiline && c == '\n')) {
        return Err(invalid(format!("{field} has control characters")));
    }
    if let Some(c) = value.chars().find(|&c| is_format_char(c)) {
        return Err(invalid(format!(
            "{field} has an invisible formatting character (U+{:04X})",
            u32::from(c)
        )));
    }
    Ok(())
}

// ------------------------------------------------------------------ responses

/// A goal as the API returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalView {
    pub id: i64,
    pub handle: String,
    /// Creator's wallet (receives the funds on release).
    pub creator: String,
    pub title: String,
    pub description: String,
    /// Token units (decimal string).
    pub target: String,
    /// Sum of confirmed contributions, token units (decimal string).
    pub raised: String,
    /// Distinct contributor wallets.
    pub contributors: u32,
    pub contribution_count: u32,
    /// Unix seconds.
    pub deadline: i64,
    /// `active`, `completed`, `released`, `refunding`, `refunded` or `expired`.
    pub status: &'static str,
    /// Trustless Work escrow contract (C...).
    pub escrow_id: Option<String>,
    pub evidence: Option<String>,
    pub created_at: i64,
    /// Hash of the release (funds to the creator), once done.
    pub release_tx_hash: Option<String>,
    /// Hash of the refund (dispute resolution paying contributors), once done.
    pub refund_tx_hash: Option<String>,
    /// Newest first, at most [`CONTRIBUTIONS_LISTED`].
    pub contributions: Vec<ContributionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributionView {
    pub contributor: String,
    /// Token units (decimal string).
    pub amount: String,
    pub tx_hash: String,
    /// Unix seconds.
    pub created_at: i64,
}

/// Totals over a goal's contributions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Raised {
    pub total: i128,
    pub contributors: usize,
    pub count: usize,
}

impl Raised {
    pub fn of(contributions: &[Contribution]) -> Self {
        let mut wallets: Vec<&str> = contributions.iter().map(|c| c.contributor.as_str()).collect();
        wallets.sort_unstable();
        wallets.dedup();
        Self {
            total: contributions.iter().map(|c| c.amount).sum(),
            contributors: wallets.len(),
            count: contributions.len(),
        }
    }
}

/// Why a refund cannot be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RefundPlanError {
    /// The escrow holds less than the contributions recorded: something is
    /// wrong (data or chain); nobody can be paid back in full.
    #[error("the escrow holds {balance} units but {recorded} units of contributions are recorded")]
    Short { balance: i128, recorded: i128 },
    #[error("the refund would pay {0} addresses, more than the {MAX_DISTRIBUTIONS} one resolution allows")]
    TooManyRecipients(usize),
    #[error("the escrow holds nothing to refund")]
    Empty,
}

/// What `resolve_dispute` pays when a goal is refunded: every contributor
/// gets the sum of their recorded contributions, and whatever the escrow
/// holds beyond that (USDC sent to it outside the backend) goes to the
/// creator, the escrow's receiver (docs/decisiones/0011). One entry per
/// wallet, sorted by wallet; adds up to `balance`, as the contract requires.
pub fn refund_plan(
    contributions: &[Contribution],
    balance: i128,
    creator: &str,
) -> Result<Vec<(String, i128)>, RefundPlanError> {
    let mut sums: std::collections::BTreeMap<&str, i128> = std::collections::BTreeMap::new();
    for c in contributions {
        *sums.entry(c.contributor.as_str()).or_default() += c.amount;
    }
    let recorded: i128 = sums.values().sum();
    if balance < recorded {
        return Err(RefundPlanError::Short { balance, recorded });
    }
    let excess = balance - recorded;
    if excess > 0 {
        *sums.entry(creator).or_default() += excess;
    }
    if sums.is_empty() {
        return Err(RefundPlanError::Empty);
    }
    if sums.len() > MAX_DISTRIBUTIONS {
        return Err(RefundPlanError::TooManyRecipients(sums.len()));
    }
    Ok(sums.into_iter().map(|(wallet, amount)| (wallet.to_string(), amount)).collect())
}

impl GoalView {
    /// `contributions` newest first.
    pub fn new(goal: Goal, contributions: &[Contribution]) -> Self {
        let raised = Raised::of(contributions);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            id: goal.id,
            handle: goal.handle,
            creator: goal.creator,
            title: goal.title,
            description: goal.description,
            target: goal.target.to_string(),
            raised: raised.total.to_string(),
            contributors: count(raised.contributors),
            contribution_count: count(raised.count),
            deadline: goal.deadline,
            status: goal.status.as_str(),
            escrow_id: goal.escrow_id,
            evidence: goal.evidence,
            created_at: goal.created_at,
            release_tx_hash: goal.release_tx,
            // A released goal may also have a resolution (what the escrow
            // held beyond the target, paid to the creator): not a refund.
            refund_tx_hash: goal
                .resolve_tx
                .filter(|_| matches!(goal.status, GoalStatus::Refunding | GoalStatus::Refunded)),
            contributions: contributions
                .iter()
                .take(CONTRIBUTIONS_LISTED)
                .map(|c| ContributionView {
                    contributor: c.contributor.clone(),
                    amount: c.amount.to_string(),
                    tx_hash: c.tx_hash.clone(),
                    created_at: c.created_at,
                })
                .collect(),
        }
    }
}

/// Response of the prepare endpoints: the transaction for the wallet to sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedTx {
    pub goal_id: i64,
    /// Where to send the signed XDR: `POST /api/goal-transactions/{id}`.
    pub transaction_id: String,
    /// Base64 XDR to sign with the wallet (Freighter `signTransaction`).
    pub unsigned_xdr: String,
    pub network_passphrase: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_765_000_000;

    fn request(title: &str, description: &str, target: &str, deadline: i64) -> NewGoalRequest {
        NewGoalRequest {
            title: title.into(),
            description: description.into(),
            target: target.into(),
            deadline,
        }
    }

    fn invalid_message(err: ApiError) -> String {
        match err {
            ApiError::InvalidGoal(m) => m,
            other => panic!("expected InvalidGoal, got {other:?}"),
        }
    }

    #[test]
    fn state_machine() {
        use GoalStatus::*;
        let all = [Draft, Active, Completed, Released, Refunding, Refunded, Expired];
        let allowed = [
            (Draft, Active),
            (Active, Completed),
            (Active, Refunding),
            (Active, Expired),
            (Completed, Released),
            (Refunding, Refunded),
            (Expired, Refunding),
        ];
        for from in all {
            for to in all {
                assert_eq!(from.can_become(to), allowed.contains(&(from, to)), "{from:?} -> {to:?}");
            }
            assert_eq!(GoalStatus::parse(from.as_str()), Some(from));
        }
        assert_eq!(GoalStatus::parse("nope"), None);
        for kind in [TxKind::Deploy, TxKind::Fund, TxKind::Complete] {
            assert_eq!(TxKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn validates_a_new_goal() {
        let ok = request("  Cámara nueva ", "Subo el review en video", "500000000", NOW + 3600)
            .validate(NOW)
            .expect("valid");
        assert_eq!(ok, ("Cámara nueva".into(), "Subo el review en video".into(), 500_000_000, NOW + 3600));

        let cases = [
            (request("", "d", "500000000", NOW + 3600), "title"),
            (request(&"t".repeat(81), "d", "500000000", NOW + 3600), "title"),
            (request("a\nb", "d", "500000000", NOW + 3600), "title"),
            (request("t\u{202E}", "d", "500000000", NOW + 3600), "title"),
            (request("t", "  ", "500000000", NOW + 3600), "description"),
            (request("t", &"d".repeat(281), "500000000", NOW + 3600), "description"),
            (request("t", "d", "9999999", NOW + 3600), "target"),
            (request("t", "d", "1000000000001", NOW + 3600), "target"),
            (request("t", "d", "500000001", NOW + 3600), "target"),
            (request("t", "d", "-500000000", NOW + 3600), "target"),
            (request("t", "d", "5e8", NOW + 3600), "target"),
            (request("t", "d", "500000000", NOW + 60), "deadline"),
            (request("t", "d", "500000000", NOW + MAX_DURATION_SECS + 1), "deadline"),
            (request("t", "d", "500000000", i64::MIN), "deadline"),
        ];
        for (req, field) in cases {
            let message = invalid_message(req.validate(NOW).expect_err(field));
            assert!(message.contains(field), "{field}: {message}");
        }
        // Line breaks are fine in the description only.
        assert!(request("t", "línea 1\nlínea 2", "10000000", NOW + MIN_DURATION_SECS).validate(NOW).is_ok());
    }

    #[test]
    fn parses_amounts_in_whole_cents() {
        assert_eq!(parse_amount("amount", "100000").expect("one cent"), CENT);
        assert_eq!(parse_amount("amount", " 25000000 ").expect("2.5 USDC"), 25_000_000);
        for bad in ["", "0", "1", "99999", "1.5", "-100000", "abc", "123456789012345678901"] {
            assert!(parse_amount("amount", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn usdc_numbers_are_exact_to_the_unit() {
        assert_eq!(usdc_number(500_000_000).expect("50").to_string(), "50.0");
        assert_eq!(usdc_number(12_345 * CENT).expect("123.45").to_string(), "123.45");
        assert_eq!(usdc_number(CENT).expect("0.01").to_string(), "0.01");
        assert_eq!(usdc_number(113 * CENT).expect("1.13").to_string(), "1.13");
        assert_eq!(usdc_number(TARGET_MAX).expect("max").as_f64(), Some(100_000.0));
        // Excess units an escrow may hold are written exactly too.
        assert_eq!(usdc_number(CENT + 1).expect("units").to_string(), "0.0100001");
        assert_eq!(usdc_number(1).expect("one unit").as_f64(), Some(0.000_000_1));
        assert_eq!(usdc_number(TARGET_MAX + 1).expect("max + 1").to_string(), "100000.0000001");
        assert_eq!(usdc_number(0), None);
        assert_eq!(usdc_number(-CENT), None);
        // Too many digits for an f64 to keep exactly.
        assert_eq!(usdc_number(10_000_000_000 * USDC_UNIT + 1), None);
    }

    fn contribution(wallet: &str, amount: i128, at: i64) -> Contribution {
        Contribution {
            tx_hash: format!("{wallet}-{at}"),
            contributor: wallet.into(),
            amount,
            created_at: at,
        }
    }

    #[test]
    fn refunds_sum_per_wallet() {
        let list = [
            contribution("GB", 3 * CENT, 3),
            contribution("GA", 2 * CENT, 2),
            contribution("GB", CENT, 1),
        ];
        assert_eq!(
            refund_plan(&list, 6 * CENT, "GC"),
            Ok(vec![("GA".into(), 2 * CENT), ("GB".into(), 4 * CENT)])
        );
        assert_eq!(
            Raised::of(&list),
            Raised {
                total: 6 * CENT,
                contributors: 2,
                count: 3
            }
        );
        assert_eq!(refund_plan(&[], 0, "GC"), Err(RefundPlanError::Empty));
    }

    #[test]
    fn refund_excess_goes_to_the_creator_and_shortfalls_stop_it() {
        let list = [contribution("GB", 3 * CENT, 2), contribution("GA", 2 * CENT, 1)];
        // 7 units beyond the recorded contributions: the creator's.
        assert_eq!(
            refund_plan(&list, 5 * CENT + 7, "GC"),
            Ok(vec![("GA".into(), 2 * CENT), ("GB".into(), 3 * CENT), ("GC".into(), 7)])
        );
        // The creator who also contributed gets both in one entry.
        assert_eq!(
            refund_plan(&list, 5 * CENT + 7, "GA"),
            Ok(vec![("GA".into(), 2 * CENT + 7), ("GB".into(), 3 * CENT)])
        );
        // Only USDC sent outside the backend: all of it to the creator.
        assert_eq!(refund_plan(&[], 9, "GC"), Ok(vec![("GC".into(), 9)]));
        assert_eq!(
            refund_plan(&list, 5 * CENT - 1, "GC"),
            Err(RefundPlanError::Short {
                balance: 5 * CENT - 1,
                recorded: 5 * CENT
            })
        );
        let many: Vec<Contribution> = (0..MAX_DISTRIBUTIONS)
            .map(|i| contribution(&format!("G{i:03}"), CENT, i64::try_from(i).expect("i")))
            .collect();
        let total = CENT * i128::try_from(MAX_DISTRIBUTIONS).expect("n");
        assert_eq!(refund_plan(&many, total, "GC").map(|p| p.len()), Ok(MAX_DISTRIBUTIONS));
        assert_eq!(
            refund_plan(&many, total + 1, "GC"),
            Err(RefundPlanError::TooManyRecipients(MAX_DISTRIBUTIONS + 1))
        );
    }

    #[test]
    fn evidence_is_optional_and_one_line() {
        assert_eq!(CompleteRequest::default().evidence().expect("none"), None);
        let blank = CompleteRequest { evidence: Some("  ".into()) };
        assert_eq!(blank.evidence().expect("blank"), None);
        let link = CompleteRequest {
            evidence: Some(" https://youtu.be/review ".into()),
        };
        assert_eq!(link.evidence().expect("link").as_deref(), Some("https://youtu.be/review"));
        let multi = CompleteRequest {
            evidence: Some("a\nb".into()),
        };
        assert!(multi.evidence().is_err());
    }
}
