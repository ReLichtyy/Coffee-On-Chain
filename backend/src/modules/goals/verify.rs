//! Checks on the transactions Trustless Work builds, before anyone signs
//! them (docs/decisiones/0011, "Sin confiar en Trustless Work").
//!
//! The platform keys sign approve, release, dispute and resolve. A
//! transaction that only had the right source account could still call
//! another contract or function, pay someone else or carry extra operations,
//! so [`check_platform_tx`] pins every part of it to what that step needs.
//! Function names and arguments follow the single-release escrow contract
//! (`contracts/escrow/src/contract.rs`); its `single-release-main` branch
//! takes no Trustless Work fee address in `release_funds` and
//! `resolve_dispute`, its `single-release-develop` branch does, so both
//! shapes are accepted; when the address is there it must match the
//! network's Trustless Work fee account ([`trustless_work_fee_address`]).

use std::collections::BTreeMap;

use stellar_xdr::{InvokeContractArgs, ScVal, TransactionEnvelope};

use super::escrow::{mismatches, EscrowState, ExpectedEscrow};
use crate::stellar_tx::{
    address_value, fee, i128_value, invocation, source_account, source_auth_subcalls, text_value, time_bounds,
    u32_value, Invocation, MAINNET_PASSPHRASE, TESTNET_PASSPHRASE,
};

/// Highest fee a platform transaction may offer: 10 XLM. A Soroban call to
/// the escrow costs well under 1 XLM; anything above this would only drain
/// the platform account.
pub const MAX_PLATFORM_FEE_STROOPS: u32 = 100_000_000;

/// Account that receives Trustless Work's 0.3 % fee on testnet
/// (`dev.api.trustlesswork.com`, `single-release-develop` contract; verified
/// against live testnet releases and API XDRs on 2026-12-08).
pub const TRUSTLESS_WORK_TESTNET_FEE_ADDRESS: &str = "GA6KH5VWPCHBOEF63X57SPX6T4H366YFFKKGCVDBTXT2N7JVL6PJCK7G";

/// Account that receives Trustless Work's 0.3 % fee on mainnet: hard-coded in
/// `single-release-main` (`contracts/escrow/src/core/escrow.rs`, commit
/// `6e4d40e25057dc51fcffd9c5cbee05eaf369380a`, read 2026-12-08).
pub const TRUSTLESS_WORK_MAINNET_FEE_ADDRESS: &str = "GBWWSOATPLIC72ZBOIM7WJCT7VCAHNWW4QUBZ2H4FORMCCIUM5ZVKSZN";

/// Trustless Work's 0.3 % fee account for `network_passphrase`, or `None` on
/// unknown networks (where transactions carrying a fee address fail closed).
pub fn trustless_work_fee_address(network_passphrase: &str) -> Option<&'static str> {
    match network_passphrase {
        TESTNET_PASSPHRASE => Some(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS),
        MAINNET_PASSPHRASE => Some(TRUSTLESS_WORK_MAINNET_FEE_ADDRESS),
        _ => None,
    }
}

/// The milestone of every goal's escrow (it has exactly one).
const MILESTONE_INDEX: u32 = 0;

/// What a platform transaction must do.
#[derive(Debug, Clone, Copy)]
pub enum PlatformCall<'a> {
    /// `approve_milestone(0, approver)`.
    Approve,
    /// `release_funds(release_signer[, trustless_work_fee_address])`.
    Release,
    /// `dispute_escrow(signer)`.
    Dispute,
    /// `resolve_dispute(dispute_resolver[, trustless_work_fee_address], distributions)`
    /// with exactly these distributions.
    Resolve(&'a [(String, i128)]),
}

impl PlatformCall<'_> {
    pub fn function(&self) -> &'static str {
        match self {
            Self::Approve => "approve_milestone",
            Self::Release => "release_funds",
            Self::Dispute => "dispute_escrow",
            Self::Resolve(_) => "resolve_dispute",
        }
    }
}

/// Whether `envelope` is exactly the platform step `call` on `escrow`,
/// signed and paid by `signer`: one `invokeHostFunction` operation calling
/// that function with the expected arguments, no authorization beyond that
/// same call by the source account, a bounded fee and an expiry. The error
/// says what differs.
pub fn check_platform_tx(
    envelope: &TransactionEnvelope,
    signer: &str,
    escrow: &str,
    fee_address: Option<&str>,
    call: &PlatformCall<'_>,
) -> Result<(), String> {
    match source_account(envelope) {
        Some(source) if source == signer => {}
        other => {
            return Err(format!(
                "it is paid by {} instead of {signer}",
                other.as_deref().unwrap_or("an unknown account")
            ))
        }
    }
    match fee(envelope) {
        Some(fee) if fee <= MAX_PLATFORM_FEE_STROOPS => {}
        other => return Err(format!("its fee {other:?} is above {MAX_PLATFORM_FEE_STROOPS} stroops")),
    }
    match time_bounds(envelope) {
        Some((_, max)) if max > 0 => {}
        _ => return Err("it never expires (no upper time bound)".into()),
    }
    let invocation =
        invocation(envelope).ok_or("it is not a single contract call (one invokeHostFunction operation)")?;
    if let Some(source) = &invocation.operation_source {
        if source != signer {
            return Err(format!("its operation acts for {source}"));
        }
    }
    let target = invocation.call;
    if target.contract_address.to_string() != escrow {
        return Err(format!("it calls {} instead of the goal's escrow {escrow}", target.contract_address));
    }
    let function = target.function_name.0.to_utf8_string_lossy();
    if function != call.function() {
        return Err(format!("it calls {function} instead of {}", call.function()));
    }
    check_args(target.args.as_slice(), signer, fee_address, call)?;
    check_auth(&invocation)
}

fn check_args(args: &[ScVal], signer: &str, expected_fee: Option<&str>, call: &PlatformCall<'_>) -> Result<(), String> {
    let is_signer = |arg: &ScVal| address_value(arg).as_deref() == Some(signer);
    let is_fee_address =
        |arg: &ScVal| expected_fee.is_some() && address_value(arg).as_deref() == expected_fee;
    let ok = match (call, args) {
        (PlatformCall::Approve, [index, approver]) => u32_value(index) == Some(MILESTONE_INDEX) && is_signer(approver),
        (PlatformCall::Release, [release_signer]) | (PlatformCall::Dispute, [release_signer]) => is_signer(release_signer),
        (PlatformCall::Release, [release_signer, fee_address]) => is_signer(release_signer) && is_fee_address(fee_address),
        (PlatformCall::Resolve(expected), [resolver, distributions]) => {
            is_signer(resolver) && same_distributions(distributions, expected)
        }
        (PlatformCall::Resolve(expected), [resolver, fee_address, distributions]) => {
            is_signer(resolver) && is_fee_address(fee_address) && same_distributions(distributions, expected)
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!("its arguments are not the expected ones for {}", call.function()))
    }
}

/// Whether `value` is a `Map<Address, i128>` with exactly the pairs of
/// `expected` (same addresses, same amounts in token units, nothing else).
fn same_distributions(value: &ScVal, expected: &[(String, i128)]) -> bool {
    let ScVal::Map(Some(map)) = value else {
        return false;
    };
    let mut got = BTreeMap::new();
    for entry in map.0.iter() {
        let (Some(address), Some(amount)) = (address_value(&entry.key), i128_value(&entry.val)) else {
            return false;
        };
        if got.insert(address, amount).is_some() {
            return false;
        }
    }
    let want: BTreeMap<String, i128> = expected.iter().cloned().collect();
    want.len() == expected.len() && got == want
}

/// At most one authorization entry, from the source account, for exactly
/// the call the operation makes and nothing below it.
fn check_auth(invocation: &Invocation<'_>) -> Result<(), String> {
    if source_auth_subcalls(invocation)?.is_empty() {
        Ok(())
    } else {
        Err("its authorization also covers other calls".into())
    }
}

// ------------------------------------------------------------- wallets

/// The fund transaction must call `fund_escrow` on the goal's escrow, from
/// the contributor, for exactly the amount asked. Checked by value (not by
/// argument position) so a reordering in the escrow contract does not break
/// contributions, while a wrong amount or payer still does.
pub fn check_fund_call(envelope: &TransactionEnvelope, escrow: &str, contributor: &str, amount: i128) -> Result<(), String> {
    let call = wallet_call(envelope, escrow, "fund_escrow")?;
    let matches = call.args.iter().any(|arg| address_value(arg).as_deref() == Some(contributor))
        && call.args.iter().any(|arg| i128_value(arg) == Some(amount));
    if matches {
        Ok(())
    } else {
        Err("it does not fund the escrow from that contributor with that amount".into())
    }
}

/// The completion must call `change_milestone_status` on the goal's escrow,
/// for milestone 0, as the creator.
pub fn check_complete_call(envelope: &TransactionEnvelope, escrow: &str, creator: &str) -> Result<(), String> {
    let call = wallet_call(envelope, escrow, "change_milestone_status")?;
    let matches = call.args.iter().any(|arg| address_value(arg).as_deref() == Some(creator))
        && call.args.iter().any(|arg| u32_value(arg) == Some(MILESTONE_INDEX));
    if matches {
        Ok(())
    } else {
        Err("it does not change milestone 0 as the creator".into())
    }
}

/// What the deploy check could verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployCheck {
    /// The escrow it initializes was found and matches the goal.
    EscrowChecked,
    /// The call is right but its escrow argument could not be decoded; the
    /// deployed escrow is checked once the deploy lands.
    EscrowNotDecoded,
}

/// The deploy must call `tw_new_single_release_escrow` with the creator as
/// signer and `initialize_escrow` as initializer. The escrow it passes to
/// the initializer, when it decodes, must be the one the goal asks for (the
/// deployed escrow is checked again on-chain before the goal goes live).
pub fn check_deploy_call(
    envelope: &TransactionEnvelope,
    creator: &str,
    expected: &ExpectedEscrow<'_>,
) -> Result<DeployCheck, String> {
    let call = invocation(envelope).ok_or("it is not a single contract call")?.call;
    let function = call.function_name.0.to_utf8_string_lossy();
    if function != "tw_new_single_release_escrow" {
        return Err(format!("it calls {function} instead of tw_new_single_release_escrow"));
    }
    let args = call.args.as_slice();
    if args.first().and_then(address_value).as_deref() != Some(creator) {
        return Err("its signer is not the creator".into());
    }
    if args.get(3).and_then(text_value).as_deref() != Some("initialize_escrow") {
        return Err("it does not initialize the escrow with initialize_escrow".into());
    }
    let escrow = match args.get(4) {
        Some(ScVal::Vec(Some(init_args))) => init_args.first().map(EscrowState::from_scval),
        _ => None,
    };
    match escrow {
        Some(Ok(escrow)) => {
            let problems = mismatches(&escrow, expected);
            if problems.is_empty() {
                Ok(DeployCheck::EscrowChecked)
            } else {
                Err(format!("the escrow it deploys is not the goal's: {}", problems.join("; ")))
            }
        }
        Some(Err(_)) | None => Ok(DeployCheck::EscrowNotDecoded),
    }
}

/// The single contract call of a wallet transaction, on `escrow`, to `function`.
fn wallet_call<'a>(envelope: &'a TransactionEnvelope, escrow: &str, function: &str) -> Result<&'a InvokeContractArgs, String> {
    let call = invocation(envelope).ok_or("it is not a single contract call")?.call;
    if call.contract_address.to_string() != escrow {
        return Err(format!("it calls {} instead of the goal's escrow", call.contract_address));
    }
    let name = call.function_name.0.to_utf8_string_lossy();
    if name != function {
        return Err(format!("it calls {name} instead of {function}"));
    }
    Ok(call)
}

#[cfg(test)]
mod tests {
    use stellar_xdr::{
        Preconditions, SorobanAuthorizationEntry, SorobanAuthorizedFunction, SorobanAuthorizedInvocation,
        SorobanCredentials, TimeBounds, TimePoint, VecM,
    };

    use super::*;
    use crate::modules::goals::escrow::test_support::{escrow_val, fresh};
    use crate::stellar_tx::test_support::{
        address_arg, call_envelope, distributions_arg, i128_arg, invoke_mut, string_arg, symbol, tx_mut, u32_arg,
        with_source_auth,
    };
    use crate::stellar_tx::{cap_max_time, decode_envelope, signature_count, PlatformKey};

    const ESCROW: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";
    const OTHER_CONTRACT: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";

    fn key(seed: u8) -> PlatformKey {
        PlatformKey::from_seed(&[seed; 32]).expect("key")
    }

    /// A platform transaction the way Trustless Work returns it: simulated
    /// (source-account auth for the call) and with an expiry.
    fn platform_tx(signer: &PlatformKey, contract: &str, function: &str, args: Vec<ScVal>) -> TransactionEnvelope {
        let mut envelope = with_source_auth(call_envelope(signer, contract, function, args, 7));
        cap_max_time(&mut envelope, 1_765_000_300).expect("expiry");
        envelope
    }

    fn approve(signer: &PlatformKey) -> TransactionEnvelope {
        platform_tx(signer, ESCROW, "approve_milestone", vec![u32_arg(0), address_arg(signer.address())])
    }

    fn check(envelope: &TransactionEnvelope, signer: &PlatformKey, call: PlatformCall<'_>) -> Result<(), String> {
        check_platform_tx(envelope, signer.address(), ESCROW, Some(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS), &call)
    }

    #[test]
    fn resolves_fee_address_per_network() {
        assert_eq!(trustless_work_fee_address(TESTNET_PASSPHRASE), Some(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS));
        assert_eq!(trustless_work_fee_address(MAINNET_PASSPHRASE), Some(TRUSTLESS_WORK_MAINNET_FEE_ADDRESS));
        assert_eq!(trustless_work_fee_address("Standalone Network ; February 2017"), None);
    }

    #[test]
    fn accepts_each_platform_step_as_built_by_trustless_work() {
        let platform = key(2);
        let resolver = key(3);
        assert_eq!(check(&approve(&platform), &platform, PlatformCall::Approve), Ok(()));
        let release = platform_tx(&platform, ESCROW, "release_funds", vec![address_arg(platform.address())]);
        assert_eq!(check(&release, &platform, PlatformCall::Release), Ok(()));
        let release_dev = platform_tx(
            &platform,
            ESCROW,
            "release_funds",
            vec![address_arg(platform.address()), address_arg(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS)],
        );
        assert_eq!(check(&release_dev, &platform, PlatformCall::Release), Ok(()));
        // Mainnet fee address is refused on testnet, and accepted on mainnet.
        let release_mainnet = platform_tx(
            &platform,
            ESCROW,
            "release_funds",
            vec![address_arg(platform.address()), address_arg(TRUSTLESS_WORK_MAINNET_FEE_ADDRESS)],
        );
        assert!(check(&release_mainnet, &platform, PlatformCall::Release).is_err(), "mainnet fee on testnet");
        assert_eq!(
            check_platform_tx(
                &release_mainnet,
                platform.address(),
                ESCROW,
                Some(TRUSTLESS_WORK_MAINNET_FEE_ADDRESS),
                &PlatformCall::Release,
            ),
            Ok(())
        );
        assert!(
            check_platform_tx(&release_dev, platform.address(), ESCROW, None, &PlatformCall::Release).is_err(),
            "unknown network fails closed on fee address"
        );
        let release_void_fee = platform_tx(
            &platform,
            ESCROW,
            "release_funds",
            vec![address_arg(platform.address()), ScVal::Void],
        );
        assert!(
            check_platform_tx(&release_void_fee, platform.address(), ESCROW, None, &PlatformCall::Release).is_err(),
            "None expected fee must not match non-address ScVal"
        );
        let dispute = platform_tx(&platform, ESCROW, "dispute_escrow", vec![address_arg(platform.address())]);
        assert_eq!(check(&dispute, &platform, PlatformCall::Dispute), Ok(()));

        let plan = vec![(key(4).address().to_string(), 30_000_000), (key(5).address().to_string(), 10_000_000)];
        let resolve = platform_tx(
            &resolver,
            ESCROW,
            "resolve_dispute",
            vec![address_arg(resolver.address()), address_arg(TRUSTLESS_WORK_TESTNET_FEE_ADDRESS), distributions_arg(&plan)],
        );
        assert_eq!(check(&resolve, &resolver, PlatformCall::Resolve(&plan)), Ok(()));
        assert!(
            check_platform_tx(&resolve, resolver.address(), ESCROW, None, &PlatformCall::Resolve(&plan)).is_err(),
            "unknown network fails closed on resolve fee address"
        );
        let resolve_main = platform_tx(
            &resolver,
            ESCROW,
            "resolve_dispute",
            vec![address_arg(resolver.address()), distributions_arg(&plan)],
        );
        assert_eq!(check(&resolve_main, &resolver, PlatformCall::Resolve(&plan)), Ok(()));
    }

    /// The confused-deputy cases: each one only had the right source account,
    /// which is all the backend checked before signing.
    #[test]
    fn refuses_anything_but_the_exact_step() {
        let platform = key(2);
        let resolver = key(3);
        let intruder = key(9);

        let cases: Vec<(&str, TransactionEnvelope, PlatformCall<'_>)> = vec![
            (
                "another contract",
                platform_tx(&platform, OTHER_CONTRACT, "approve_milestone", vec![u32_arg(0), address_arg(platform.address())]),
                PlatformCall::Approve,
            ),
            (
                "another function",
                platform_tx(&platform, ESCROW, "update_escrow", vec![address_arg(platform.address())]),
                PlatformCall::Approve,
            ),
            (
                "a token transfer",
                platform_tx(
                    &platform,
                    OTHER_CONTRACT,
                    "transfer",
                    vec![address_arg(platform.address()), address_arg(intruder.address()), i128_arg(1)],
                ),
                PlatformCall::Release,
            ),
            (
                "another approver",
                platform_tx(&platform, ESCROW, "approve_milestone", vec![u32_arg(0), address_arg(intruder.address())]),
                PlatformCall::Approve,
            ),
            (
                "another milestone",
                platform_tx(&platform, ESCROW, "approve_milestone", vec![u32_arg(1), address_arg(platform.address())]),
                PlatformCall::Approve,
            ),
            (
                "extra argument",
                platform_tx(
                    &platform,
                    ESCROW,
                    "dispute_escrow",
                    vec![address_arg(platform.address()), address_arg(intruder.address())],
                ),
                PlatformCall::Dispute,
            ),
            (
                "another fee address on release",
                platform_tx(
                    &platform,
                    ESCROW,
                    "release_funds",
                    vec![address_arg(platform.address()), address_arg(intruder.address())],
                ),
                PlatformCall::Release,
            ),
            (
                "fee address that is not an address",
                platform_tx(&platform, ESCROW, "release_funds", vec![address_arg(platform.address()), i128_arg(5)]),
                PlatformCall::Release,
            ),
        ];
        for (name, envelope, call) in cases {
            assert!(check(&envelope, &platform, call).is_err(), "{name}");
        }

        // Another source account.
        assert!(check(&approve(&intruder), &platform, PlatformCall::Approve).is_err(), "source");

        // Resolve paying someone else, or a different amount, or an extra wallet.
        let plan = vec![(key(4).address().to_string(), 30_000_000)];
        for (name, distributions) in [
            ("other wallet", vec![(intruder.address().to_string(), 30_000_000)]),
            ("other amount", vec![(key(4).address().to_string(), 30_000_001)]),
            (
                "extra wallet",
                vec![(key(4).address().to_string(), 30_000_000), (intruder.address().to_string(), 1)],
            ),
            ("nothing", vec![]),
        ] {
            let resolve = platform_tx(
                &resolver,
                ESCROW,
                "resolve_dispute",
                vec![address_arg(resolver.address()), distributions_arg(&distributions)],
            );
            assert!(check(&resolve, &resolver, PlatformCall::Resolve(&plan)).is_err(), "{name}");
        }
        // The right distributions, but the 0.3 % fee sent to another account.
        let resolve = platform_tx(
            &resolver,
            ESCROW,
            "resolve_dispute",
            vec![address_arg(resolver.address()), address_arg(intruder.address()), distributions_arg(&plan)],
        );
        assert!(check(&resolve, &resolver, PlatformCall::Resolve(&plan)).is_err(), "another fee address on resolve");
    }

    #[test]
    fn refuses_unsafe_envelopes() {
        let platform = key(2);
        let intruder = key(9);

        let mut expensive = approve(&platform);
        tx_mut(&mut expensive).fee = MAX_PLATFORM_FEE_STROOPS + 1;
        assert!(check(&expensive, &platform, PlatformCall::Approve).is_err(), "fee");

        let mut forever = approve(&platform);
        tx_mut(&mut forever).cond = Preconditions::Time(TimeBounds {
            min_time: TimePoint(0),
            max_time: TimePoint(0),
        });
        assert!(check(&forever, &platform, PlatformCall::Approve).is_err(), "no expiry");
        tx_mut(&mut forever).cond = Preconditions::None;
        assert!(check(&forever, &platform, PlatformCall::Approve).is_err(), "no time bounds");

        // A second operation (any type) after the call.
        let mut two_ops = approve(&platform);
        let mut ops = tx_mut(&mut two_ops).operations.to_vec();
        ops.push(ops[0].clone());
        tx_mut(&mut two_ops).operations = ops.try_into().expect("ops");
        assert!(check(&two_ops, &platform, PlatformCall::Approve).is_err(), "two operations");

        // The operation acting for another account.
        let mut other_source = approve(&platform);
        let mut ops = tx_mut(&mut other_source).operations.to_vec();
        ops[0].source_account = Some(stellar_xdr::MuxedAccount::Ed25519(stellar_xdr::Uint256(
            crate::stellar::account_public_key(intruder.address()).expect("key"),
        )));
        tx_mut(&mut other_source).operations = ops.try_into().expect("ops");
        assert!(check(&other_source, &platform, PlatformCall::Approve).is_err(), "operation source");

        // Authorization with sub-invocations (e.g. a token transfer).
        let mut nested = approve(&platform);
        let op = invoke_mut(&mut nested);
        let mut auth = op.auth.to_vec();
        let inner = call_envelope(&platform, OTHER_CONTRACT, "transfer", vec![], 1);
        let inner_call = invocation(&inner).expect("call").call.clone();
        auth[0].root_invocation.sub_invocations = vec![SorobanAuthorizedInvocation {
            function: SorobanAuthorizedFunction::ContractFn(inner_call.clone()),
            sub_invocations: VecM::default(),
        }]
        .try_into()
        .expect("subs");
        op.auth = auth.try_into().expect("auth");
        assert!(check(&nested, &platform, PlatformCall::Approve).is_err(), "sub-invocation");

        // Authorization for a different call, or by another address.
        let mut wrong_root = approve(&platform);
        let op = invoke_mut(&mut wrong_root);
        op.auth = vec![SorobanAuthorizationEntry {
            credentials: SorobanCredentials::SourceAccount,
            root_invocation: SorobanAuthorizedInvocation {
                function: SorobanAuthorizedFunction::ContractFn(inner_call),
                sub_invocations: VecM::default(),
            },
        }]
        .try_into()
        .expect("auth");
        assert!(check(&wrong_root, &platform, PlatformCall::Approve).is_err(), "auth root");

        let mut two_auth = approve(&platform);
        let op = invoke_mut(&mut two_auth);
        let mut auth = op.auth.to_vec();
        auth.push(auth[0].clone());
        op.auth = auth.try_into().expect("auth");
        assert!(check(&two_auth, &platform, PlatformCall::Approve).is_err(), "two auth entries");

        // No auth entries at all is fine (the network rejects it; nothing to abuse).
        let mut no_auth = approve(&platform);
        invoke_mut(&mut no_auth).auth = VecM::default();
        assert_eq!(check(&no_auth, &platform, PlatformCall::Approve), Ok(()));
    }

    #[test]
    fn wallet_calls_must_target_the_goal() {
        let creator = key(1);
        let complete = call_envelope(
            &creator,
            ESCROW,
            "change_milestone_status",
            vec![u32_arg(0), string_arg("completed"), string_arg("link"), address_arg(creator.address())],
            1,
        );
        assert_eq!(check_complete_call(&complete, ESCROW, creator.address()), Ok(()));
        assert!(check_complete_call(&complete, OTHER_CONTRACT, creator.address()).is_err());
        assert!(check_complete_call(&complete, ESCROW, key(2).address()).is_err());
        let other_fn = call_envelope(&creator, ESCROW, "dispute_escrow", vec![address_arg(creator.address())], 1);
        assert!(check_complete_call(&other_fn, ESCROW, creator.address()).is_err());

        let bob = key(4);
        let fund = call_envelope(&bob, ESCROW, "fund_escrow", vec![address_arg(bob.address()), i128_arg(5)], 1);
        assert_eq!(check_fund_call(&fund, ESCROW, bob.address(), 5), Ok(()));
        assert!(check_fund_call(&fund, ESCROW, bob.address(), 6).is_err());
        assert!(check_fund_call(&fund, OTHER_CONTRACT, bob.address(), 5).is_err());
    }

    #[test]
    fn deploy_must_initialize_the_goals_escrow() {
        let creator = key(1);
        let platform = key(2);
        let resolver = key(3);
        let expected = ExpectedEscrow {
            engagement_id: Some("coffeeonchain-ana-1"),
            creator: creator.address(),
            platform: platform.address(),
            dispute_resolver: resolver.address(),
            amount: 500_000_000,
            trustline: OTHER_CONTRACT,
        };
        let deploy = |escrow: ScVal, signer: &str| {
            call_envelope(
                &creator,
                OTHER_CONTRACT,
                "tw_new_single_release_escrow",
                vec![
                    address_arg(signer),
                    ScVal::Void,
                    ScVal::Void,
                    symbol("initialize_escrow"),
                    ScVal::Vec(Some(vec![escrow].try_into().expect("vec"))),
                    ScVal::Vec(Some(stellar_xdr::ScVec::default())),
                ],
                1,
            )
        };
        let good = escrow_val(&fresh(&expected));
        assert_eq!(check_deploy_call(&deploy(good.clone(), creator.address()), creator.address(), &expected), Ok(DeployCheck::EscrowChecked));
        assert!(check_deploy_call(&deploy(good, platform.address()), creator.address(), &expected).is_err(), "signer");

        let mut stolen = fresh(&expected);
        stolen.roles.receiver = key(9).address().into();
        let err = check_deploy_call(&deploy(escrow_val(&stolen), creator.address()), creator.address(), &expected)
            .expect_err("receiver");
        assert!(err.contains("receiver"), "{err}");

        // An escrow argument in another shape: checked on-chain after the deploy.
        assert_eq!(
            check_deploy_call(&deploy(ScVal::Void, creator.address()), creator.address(), &expected),
            Ok(DeployCheck::EscrowNotDecoded)
        );
        let other_fn = call_envelope(&creator, OTHER_CONTRACT, "deploy", vec![address_arg(creator.address())], 1);
        assert!(check_deploy_call(&other_fn, creator.address(), &expected).is_err());
    }

    /// Real unsigned `release_funds` and `resolve_dispute` XDRs returned by
    /// `dev.api.trustlesswork.com` on testnet (2026-12-08). Regression test:
    /// previously `verify.rs` pinned the mainnet fee address (`GBWWSOAT...`),
    /// so every live testnet release and refund was refused.
    #[test]
    fn accepts_real_testnet_release_and_resolve_xdrs() {
        const REAL_RELEASE_XDR: &str = "\
AAAAAgAAAAARwXBF/AKl/OJbwPF+pLUtc9L9sNd9K9v6eUON2k/RPAAAhTYAXaXdAAAABQAAAAEAAAAAAAAAAAAAAABrGDl5AAAAAAAAAAEAAAAAAAAAGAAAAAAAAAABfdqIjm98rhdoZ5IMXOOhREVeIq1IFdolcy4HBFABHTQAAAANcmVsZWFzZV9mdW5kcwAAAAAAAAIAAAASAAAAAAAAAAARwXBF/AKl/OJbwPF+pLUtc9L9sNd9K9v6eUON2k/RPAAAABIAAAAAAAAAADyj9rZ4jhcQvt37+T7+nw+/ewUqlGFUYZ3npv01X56RAAAAAQAAAAAAAAAAAAAAAX3aiI5vfK4XaGeSDFzjoURFXiKtSBXaJXMuBwRQAR00AAAADXJlbGVhc2VfZnVuZHMAAAAAAAACAAAAEgAAAAAAAAAAEcFwRfwCpfziW8DxfqS1LXPS/bDXfSvb+nlDjdpP0TwAAAASAAAAAAAAAAA8o/a2eI4XEL7d+/k+/p8Pv3sFKpRhVGGd56b9NV+ekQAAAAAAAAABAAAAAAAAAAMAAAAGAAAAAVBFzV7Acpp2j9WtAlBYUt9PAo3Ogw5axSIJukhIOy8BAAAAFAAAAAEAAAAGAAAAAX3aiI5vfK4XaGeSDFzjoURFXiKtSBXaJXMuBwRQAR00AAAAFAAAAAEAAAAHfD97Kvkq2GCScIsjur+A+eEwjX884YtwO5SZGS7Mk0sAAAAEAAAAAQAAAAA8o/a2eI4XEL7d+/k+/p8Pv3sFKpRhVGGd56b9NV+ekQAAAAFVU0RDAAAAAEI+fQXy7K+/7BkrIVo/G+lq7bjY5wJUq+NBPgIH3layAAAAAQAAAABJRG+k1l796u5+akB5AIeuUWIKNDgEEG6ES4O+li9BWQAAAAFVU0RDAAAAAEI+fQXy7K+/7BkrIVo/G+lq7bjY5wJUq+NBPgIH3layAAAABgAAAAFQRc1ewHKado/VrQJQWFLfTwKNzoMOWsUiCbpISDsvAQAAABAAAAABAAAAAgAAAA8AAAAHQmFsYW5jZQAAAAASAAAAAX3aiI5vfK4XaGeSDFzjoURFXiKtSBXaJXMuBwRQAR00AAAAAQAAAAYAAAABfdqIjm98rhdoZ5IMXOOhREVeIq1IFdolcy4HBFABHTQAAAAQAAAAAQAAAAEAAAAPAAAABkVzY3JvdwAAAAAAAQATUwYAAADoAAAGmAAAAAAAAEJoAAAAAA==";

        const REAL_RESOLVE_XDR: &str = "\
AAAAAgAAAADwgOBmeaMYtDgcVaoasORcAneNZX+Xg3UONlCP9KDBLQAAukUAXaXeAAAAAgAAAAEAAAAAAAAAAAAAAABrGDl6AAAAAAAAAAEAAAAAAAAAGAAAAAAAAAABa7mg97+dlWhZ5vhiQbzHwnPoG5cpr9+DSSN5uH3u7t4AAAAPcmVzb2x2ZV9kaXNwdXRlAAAAAAMAAAASAAAAAAAAAADwgOBmeaMYtDgcVaoasORcAneNZX+Xg3UONlCP9KDBLQAAABIAAAAAAAAAADyj9rZ4jhcQvt37+T7+nw+/ewUqlGFUYZ3npv01X56RAAAAEQAAAAEAAAACAAAAEgAAAAAAAAAAV5A0+qXZTsVOQf41fZ8Zt72LTOpmKQH2LdekTropVOYAAAAKAAAAAAAAAAAAAAAAAExLQAAAABIAAAAAAAAAAGkHOYRGiVWdufOc+1z7AOOxEa1Rd1zKbQq0nDcwrYmwAAAACgAAAAAAAAAAAAAAAACYloAAAAABAAAAAAAAAAAAAAABa7mg97+dlWhZ5vhiQbzHwnPoG5cpr9+DSSN5uH3u7t4AAAAPcmVzb2x2ZV9kaXNwdXRlAAAAAAMAAAASAAAAAAAAAADwgOBmeaMYtDgcVaoasORcAneNZX+Xg3UONlCP9KDBLQAAABIAAAAAAAAAADyj9rZ4jhcQvt37+T7+nw+/ewUqlGFUYZ3npv01X56RAAAAEQAAAAEAAAACAAAAEgAAAAAAAAAAV5A0+qXZTsVOQf41fZ8Zt72LTOpmKQH2LdekTropVOYAAAAKAAAAAAAAAAAAAAAAAExLQAAAABIAAAAAAAAAAGkHOYRGiVWdufOc+1z7AOOxEa1Rd1zKbQq0nDcwrYmwAAAACgAAAAAAAAAAAAAAAACYloAAAAAAAAAAAQAAAAAAAAADAAAABgAAAAFQRc1ewHKado/VrQJQWFLfTwKNzoMOWsUiCbpISDsvAQAAABQAAAABAAAABgAAAAFruaD3v52VaFnm+GJBvMfCc+gblymv34NJI3m4fe7u3gAAABQAAAABAAAAB3w/eyr5KthgknCLI7q/gPnhMI1/POGLcDuUmRkuzJNLAAAABQAAAAEAAAAAPKP2tniOFxC+3fv5Pv6fD797BSqUYVRhneem/TVfnpEAAAABVVNEQwAAAABCPn0F8uyvv+wZKyFaPxvpau242OcCVKvjQT4CB95WsgAAAAEAAAAAV5A0+qXZTsVOQf41fZ8Zt72LTOpmKQH2LdekTropVOYAAAABVVNEQwAAAABCPn0F8uyvv+wZKyFaPxvpau242OcCVKvjQT4CB95WsgAAAAEAAAAAaQc5hEaJVZ2585z7XPsA47ERrVF3XMptCrScNzCtibAAAAABVVNEQwAAAABCPn0F8uyvv+wZKyFaPxvpau242OcCVKvjQT4CB95WsgAAAAYAAAABUEXNXsBymnaP1a0CUFhS308Cjc6DDlrFIgm6SEg7LwEAAAAQAAAAAQAAAAIAAAAPAAAAB0JhbGFuY2UAAAAAEgAAAAFruaD3v52VaFnm+GJBvMfCc+gblymv34NJI3m4fe7u3gAAAAEAAAAGAAAAAWu5oPe/nZVoWeb4YkG8x8Jz6BuXKa/fg0kjebh97u7eAAAAEAAAAAEAAAABAAAADwAAAAZFc2Nyb3cAAAAAAAEAGHPyAAABXAAABwAAAAAAAABc7wAAAAA=";

        let release = decode_envelope(REAL_RELEASE_XDR).expect("decode real release XDR");
        assert_eq!(signature_count(&release), 0, "fixture must be unsigned");
        let platform = "GAI4C4CF7QBKL7HCLPAPC7VEWUWXHUX5WDLX2K637J4UHDO2J7ITZPQE";
        let release_escrow = "CB65VCEON56K4F3IM6JAYXHDUFCEKXRCVVEBLWRFOMXAOBCQAEOTJGMI";
        assert_eq!(
            check_platform_tx(
                &release,
                platform,
                release_escrow,
                trustless_work_fee_address(TESTNET_PASSPHRASE),
                &PlatformCall::Release,
            ),
            Ok(())
        );
        assert!(
            check_platform_tx(
                &release,
                platform,
                release_escrow,
                trustless_work_fee_address(MAINNET_PASSPHRASE),
                &PlatformCall::Release,
            )
            .is_err(),
            "testnet release must not pass mainnet fee check"
        );

        let resolve = decode_envelope(REAL_RESOLVE_XDR).expect("decode real resolve XDR");
        assert_eq!(signature_count(&resolve), 0, "fixture must be unsigned");
        let resolver = "GDYIBYDGPGRRRNBYDRK2UGVQ4ROAE54NMV7ZPA3VBY3FBD7UUDAS36HU";
        let resolve_escrow = "CBV3TIHXX6OZK2CZ434GEQN4Y7BHH2A3S4U27X4DJERXTOD553XN5YPF";
        let plan = vec![
            ("GBLZANH2UXMU5RKOIH7DK7M7DG333C2M5JTCSAPWFXL2ITV2FFKON6AL".to_string(), 5_000_000),
            ("GBUQOOMEI2EVLHNZ6OOPWXH3ADR3CENNKF3VZSTNBK2JYNZQVWE3AAYV".to_string(), 10_000_000),
        ];
        assert_eq!(
            check_platform_tx(
                &resolve,
                resolver,
                resolve_escrow,
                trustless_work_fee_address(TESTNET_PASSPHRASE),
                &PlatformCall::Resolve(&plan),
            ),
            Ok(())
        );
        assert!(
            check_platform_tx(
                &resolve,
                resolver,
                resolve_escrow,
                trustless_work_fee_address(MAINNET_PASSPHRASE),
                &PlatformCall::Resolve(&plan),
            )
            .is_err(),
            "testnet resolve must not pass mainnet fee check"
        );
        let wrong_plan = vec![
            ("GBLZANH2UXMU5RKOIH7DK7M7DG333C2M5JTCSAPWFXL2ITV2FFKON6AL".to_string(), 5_000_001),
            ("GBUQOOMEI2EVLHNZ6OOPWXH3ADR3CENNKF3VZSTNBK2JYNZQVWE3AAYV".to_string(), 10_000_000),
        ];
        assert!(
            check_platform_tx(
                &resolve,
                resolver,
                resolve_escrow,
                trustless_work_fee_address(TESTNET_PASSPHRASE),
                &PlatformCall::Resolve(&wrong_plan),
            )
            .is_err(),
            "altered distribution must fail"
        );
    }
}
