//! Checks on the transactions the ACTA API builds, before the issuer key
//! signs them (docs/decisiones/0012, "Sin confiar en ACTA"). Same idea as
//! `modules::goals::verify`: a transaction with the right source account
//! could still call another contract, pay someone else or carry extra
//! operations, so every part of it is pinned to what the step needs.
//!
//! Function names and arguments follow ACTA's contracts
//! (github.com/ACTA-Team/contracts-acta, read 2026-12-08):
//! `deploy_sponsored(deployer, owner, did_uri, user_salt)` on the
//! vc-vault-factory and `issue(vc_id, vc_data, vault_contract, issuer_addr,
//! issuer_did)` on the vault, which charges the factory's fee with a
//! `transfer` from the issuer.

use stellar_xdr::{InvokeContractArgs, ScVal, SorobanAuthorizedFunction, SorobanAuthorizedInvocation, TransactionEnvelope};

use crate::stellar_tx::{
    address_value, fee, i128_value, invocation, source_account, source_auth_subcalls, time_bounds, Invocation,
};

/// Highest network fee a rewards transaction may offer: 3 XLM, the rewards'
/// own cap (not the goals' 10 XLM). On testnet, `deploy_sponsored` asks ~0.57
/// XLM and `issue` asks ~1.0 XLM because Soroban persistent storage rent for
/// the encrypted VC is ~0.95-1.0 XLM; 3 XLM leaves headroom for rent and
/// inclusion-fee fluctuations while staying well under the 5 XLM issuance fee.
pub const MAX_NETWORK_FEE_STROOPS: u32 = 30_000_000;

/// Highest issuance fee the issuer lets a vault transfer: 5 XLM, the
/// factory's standard fee on testnet (`quote_fee`, read 2026-12-08). If ACTA
/// raises it, issuing stops until this is reviewed.
pub const MAX_ISSUANCE_FEE_STROOPS: i128 = 50_000_000;

/// Longest `vc_data` the vault takes (`MAX_VC_DATA_LEN`).
const MAX_VC_DATA_BYTES: usize = 10_000;

/// The vault deploy the issuer sponsors for a supporter.
#[derive(Debug, Clone, Copy)]
pub struct ExpectedDeploy<'a> {
    pub issuer: &'a str,
    pub factory: &'a str,
    pub owner: &'a str,
    pub did_uri: &'a str,
    /// Latest `maxTime` accepted (unix seconds).
    pub expires_by: u64,
}

/// The issue of one supporter credential.
#[derive(Debug, Clone, Copy)]
pub struct ExpectedIssue<'a> {
    pub issuer: &'a str,
    pub issuer_did: &'a str,
    /// The supporter's vault: the called contract and `vault_contract`.
    pub vault: &'a str,
    pub vc_id: &'a str,
    /// Token of the issuance fee: the native asset's (XLM) contract.
    pub fee_token: &'a str,
    pub expires_by: u64,
}

/// Whether `envelope` is exactly `deploy_sponsored(issuer, owner, did_uri,
/// 32 zero bytes)` on the factory, paid and authorized by the issuer alone
/// (no authorization below the call). The error says what differs.
pub fn check_vault_deploy(envelope: &TransactionEnvelope, expected: &ExpectedDeploy<'_>) -> Result<(), String> {
    let invocation = check_envelope(envelope, expected.issuer, expected.expires_by)?;
    let call = check_target(invocation.call, expected.factory, "deploy_sponsored")?;
    let ok = match call.args.as_slice() {
        [deployer, owner, did_uri, salt] => {
            address_value(deployer).as_deref() == Some(expected.issuer)
                && address_value(owner).as_deref() == Some(expected.owner)
                && string_value(did_uri) == Some(expected.did_uri)
                && matches!(salt, ScVal::Bytes(bytes) if bytes.0.as_slice() == [0u8; 32].as_slice())
        }
        _ => false,
    };
    if !ok {
        return Err(format!("its arguments are not ({}, {}, {}, zero salt)", expected.issuer, expected.owner, expected.did_uri));
    }
    if !source_auth_subcalls(&invocation)?.is_empty() {
        return Err("its authorization also covers other calls".into());
    }
    Ok(())
}

/// Whether `envelope` is exactly `issue(vc_id, <payload>, vault, issuer,
/// issuer_did)` on the supporter's vault, paid by the issuer, whose only
/// authorization below the call is the issuance fee: one `transfer` of at
/// most [`MAX_ISSUANCE_FEE_STROOPS`] of XLM from the issuer. The payload is
/// only checked for size: ACTA encrypts it, so its bytes are not ours.
pub fn check_issue(envelope: &TransactionEnvelope, expected: &ExpectedIssue<'_>) -> Result<(), String> {
    let invocation = check_envelope(envelope, expected.issuer, expected.expires_by)?;
    let call = check_target(invocation.call, expected.vault, "issue")?;
    let ok = match call.args.as_slice() {
        [vc_id, vc_data, vault_contract, issuer, issuer_did] => {
            string_value(vc_id) == Some(expected.vc_id)
                && string_value(vc_data).is_some_and(|data| !data.is_empty() && data.len() <= MAX_VC_DATA_BYTES)
                && address_value(vault_contract).as_deref() == Some(expected.vault)
                && address_value(issuer).as_deref() == Some(expected.issuer)
                && string_value(issuer_did) == Some(expected.issuer_did)
        }
        _ => false,
    };
    if !ok {
        return Err(format!(
            "its arguments are not ({}, <payload>, {}, {}, {})",
            expected.vc_id, expected.vault, expected.issuer, expected.issuer_did
        ));
    }
    match source_auth_subcalls(&invocation)? {
        [] => Ok(()),
        [fee] => check_fee_transfer(fee, expected),
        more => Err(format!("its authorization covers {} other calls, expected at most the fee", more.len())),
    }
}

/// The fee the vault charges: `transfer(issuer, <fee destination>, amount)`
/// on the XLM contract, 0 < amount <= [`MAX_ISSUANCE_FEE_STROOPS`], nothing
/// below it. The destination is the factory's to set.
fn check_fee_transfer(fee: &SorobanAuthorizedInvocation, expected: &ExpectedIssue<'_>) -> Result<(), String> {
    let SorobanAuthorizedFunction::ContractFn(call) = &fee.function else {
        return Err("its authorization covers a contract deploy".into());
    };
    if call.contract_address.to_string() != expected.fee_token
        || call.function_name.0.as_slice() != b"transfer"
        || !fee.sub_invocations.is_empty()
    {
        return Err(format!(
            "its authorization covers {}.{} instead of the XLM fee transfer",
            call.contract_address,
            call.function_name.0.to_utf8_string_lossy()
        ));
    }
    match call.args.as_slice() {
        [from, ScVal::Address(_), amount] if address_value(from).as_deref() == Some(expected.issuer) => {
            match i128_value(amount) {
                Some(amount) if amount > 0 && amount <= MAX_ISSUANCE_FEE_STROOPS => Ok(()),
                other => Err(format!(
                    "its fee transfer of {other:?} stroops is not between 1 and {MAX_ISSUANCE_FEE_STROOPS}"
                )),
            }
        }
        _ => Err("its fee transfer is not from the issuer".into()),
    }
}

/// Source and payer `signer`, bounded fee, an expiry no later than
/// `expires_by`, and a single contract call acting for `signer`.
fn check_envelope<'a>(envelope: &'a TransactionEnvelope, signer: &str, expires_by: u64) -> Result<Invocation<'a>, String> {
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
        Some(fee) if fee <= MAX_NETWORK_FEE_STROOPS => {}
        other => return Err(format!("its fee {other:?} is above {MAX_NETWORK_FEE_STROOPS} stroops")),
    }
    match time_bounds(envelope) {
        Some((_, max)) if max > 0 && max <= expires_by => {}
        other => return Err(format!("its expiry {other:?} is not set or later than {expires_by}")),
    }
    let invocation =
        invocation(envelope).ok_or("it is not a single contract call (one invokeHostFunction operation)")?;
    if let Some(source) = &invocation.operation_source {
        if source != signer {
            return Err(format!("its operation acts for {source}"));
        }
    }
    Ok(invocation)
}

fn check_target<'a>(call: &'a InvokeContractArgs, contract: &str, function: &str) -> Result<&'a InvokeContractArgs, String> {
    if call.contract_address.to_string() != contract {
        return Err(format!("it calls {} instead of {contract}", call.contract_address));
    }
    if call.function_name.0.as_slice() != function.as_bytes() {
        return Err(format!("it calls {} instead of {function}", call.function_name.0.to_utf8_string_lossy()));
    }
    Ok(call)
}

/// Text of a Soroban `String` argument (not a symbol), when it is UTF-8.
fn string_value(value: &ScVal) -> Option<&str> {
    match value {
        ScVal::String(s) => std::str::from_utf8(s.0.as_slice()).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use stellar_xdr::{BytesM, Preconditions, ScBytes, SorobanAuthorizationEntry, SorobanCredentials, TimeBounds, TimePoint, VecM};

    use super::*;
    use crate::stellar_tx::test_support::{
        address_arg, call_envelope, i128_arg, invoke_mut, string_arg, tx_mut, with_source_auth,
    };
    use crate::stellar_tx::{cap_max_time, decode_envelope, native_asset_contract, network_id, signature_count, PlatformKey, TESTNET_PASSPHRASE};

    const FACTORY: &str = "CDRFQRIP4FA3WMPWCSAM3XEY6EM6EGKRYZRSCSVZ5NHCF6AGEVR2XEPQ";
    const VAULT: &str = "CDAKT2LTVZT7SUOXGCJEP3O67JCQFBR77KMLFG3AEF43L6ZPKYLK7FJ5";
    const OTHER_CONTRACT: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
    const ISSUER_DID: &str = "did:stellar:testnet:issuer";
    const VC_ID: &str = "sup-GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
    const FEE_DEST: &str = "GAP7AUGY2Q2NKIHJ2XMZAGVHD7KDF2UAUEPXE5HRXL7BOXRWDHXHG6IY";
    const EXPIRES_BY: u64 = 1_765_000_300;

    fn key(seed: u8) -> PlatformKey {
        PlatformKey::from_seed(&[seed; 32]).expect("key")
    }

    fn xlm() -> String {
        native_asset_contract(network_id(TESTNET_PASSPHRASE)).expect("xlm")
    }

    fn zero_salt() -> ScVal {
        ScVal::Bytes(ScBytes(BytesM::try_from(vec![0u8; 32]).expect("bytes")))
    }

    fn did_uri(owner: &str) -> String {
        format!("did:pkh:stellar:testnet:{owner}")
    }

    fn deploy_args(issuer: &str, owner: &str) -> Vec<ScVal> {
        vec![address_arg(issuer), address_arg(owner), string_arg(&did_uri(owner)), zero_salt()]
    }

    /// A transaction the way ACTA returns it: simulated (source-account auth
    /// for the call) and with an expiry.
    fn prepared(signer: &PlatformKey, contract: &str, function: &str, args: Vec<ScVal>) -> TransactionEnvelope {
        let mut envelope = with_source_auth(call_envelope(signer, contract, function, args, 7));
        cap_max_time(&mut envelope, EXPIRES_BY).expect("expiry");
        envelope
    }

    fn deploy(issuer: &PlatformKey, owner: &str) -> TransactionEnvelope {
        prepared(issuer, FACTORY, "deploy_sponsored", deploy_args(issuer.address(), owner))
    }

    fn check_deploy(envelope: &TransactionEnvelope, issuer: &PlatformKey, owner: &str) -> Result<(), String> {
        let did = did_uri(owner);
        check_vault_deploy(
            envelope,
            &ExpectedDeploy {
                issuer: issuer.address(),
                factory: FACTORY,
                owner,
                did_uri: &did,
                expires_by: EXPIRES_BY,
            },
        )
    }

    fn issue_args(issuer: &str) -> Vec<ScVal> {
        vec![
            string_arg(VC_ID),
            string_arg("ciphertext-from-acta"),
            address_arg(VAULT),
            address_arg(issuer),
            string_arg(ISSUER_DID),
        ]
    }

    fn fee_transfer(from: &str, to: &str, amount: i128) -> SorobanAuthorizedInvocation {
        let token = xlm();
        let call = call_envelope(&key(1), &token, "transfer", vec![address_arg(from), address_arg(to), i128_arg(amount)], 1);
        SorobanAuthorizedInvocation {
            function: SorobanAuthorizedFunction::ContractFn(invocation(&call).expect("call").call.clone()),
            sub_invocations: VecM::default(),
        }
    }

    /// An issue as ACTA returns it: the fee transfer under the issuer's auth.
    fn issue_with(issuer: &PlatformKey, args: Vec<ScVal>, subs: Vec<SorobanAuthorizedInvocation>) -> TransactionEnvelope {
        let mut envelope = prepared(issuer, VAULT, "issue", args);
        let op = invoke_mut(&mut envelope);
        let mut auth = op.auth.to_vec();
        auth[0].root_invocation.sub_invocations = subs.try_into().expect("subs");
        op.auth = auth.try_into().expect("auth");
        envelope
    }

    fn issue(issuer: &PlatformKey) -> TransactionEnvelope {
        issue_with(issuer, issue_args(issuer.address()), vec![fee_transfer(issuer.address(), FEE_DEST, 50_000_000)])
    }

    fn check_issue_tx(envelope: &TransactionEnvelope, issuer: &PlatformKey) -> Result<(), String> {
        let token = xlm();
        check_issue(
            envelope,
            &ExpectedIssue {
                issuer: issuer.address(),
                issuer_did: ISSUER_DID,
                vault: VAULT,
                vc_id: VC_ID,
                fee_token: &token,
                expires_by: EXPIRES_BY,
            },
        )
    }

    #[test]
    fn accepts_the_vault_deploy_and_the_issue_as_acta_builds_them() {
        let issuer = key(2);
        let owner = key(5);
        assert_eq!(check_deploy(&deploy(&issuer, owner.address()), &issuer, owner.address()), Ok(()));
        assert_eq!(check_issue_tx(&issue(&issuer), &issuer), Ok(()));
        // With fees off the vault transfers nothing.
        let free = issue_with(&issuer, issue_args(issuer.address()), vec![]);
        assert_eq!(check_issue_tx(&free, &issuer), Ok(()));
    }

    #[test]
    fn refuses_a_deploy_that_differs_in_any_field() {
        let issuer = key(2);
        let owner = key(5);
        let intruder = key(9);
        let o = owner.address();
        let cases: Vec<(&str, TransactionEnvelope)> = vec![
            ("paid by another account", deploy(&intruder, o)),
            ("other factory", prepared(&issuer, OTHER_CONTRACT, "deploy_sponsored", deploy_args(issuer.address(), o))),
            ("other function", prepared(&issuer, FACTORY, "deploy", deploy_args(issuer.address(), o))),
            ("another deployer", prepared(&issuer, FACTORY, "deploy_sponsored", deploy_args(intruder.address(), o))),
            ("another owner", deploy(&issuer, intruder.address())),
            (
                "another DID",
                prepared(
                    &issuer,
                    FACTORY,
                    "deploy_sponsored",
                    vec![address_arg(issuer.address()), address_arg(o), string_arg("did:pkh:stellar:testnet:x"), zero_salt()],
                ),
            ),
            (
                "another salt",
                prepared(
                    &issuer,
                    FACTORY,
                    "deploy_sponsored",
                    vec![
                        address_arg(issuer.address()),
                        address_arg(o),
                        string_arg(&did_uri(o)),
                        ScVal::Bytes(ScBytes(BytesM::try_from(vec![1u8; 32]).expect("bytes"))),
                    ],
                ),
            ),
            ("missing argument", prepared(&issuer, FACTORY, "deploy_sponsored", deploy_args(issuer.address(), o)[..3].to_vec())),
        ];
        for (name, envelope) in cases {
            assert!(check_deploy(&envelope, &issuer, o).is_err(), "{name}");
        }

        // Authorization of anything below the deploy (e.g. a token transfer).
        let mut nested = deploy(&issuer, o);
        let op = invoke_mut(&mut nested);
        let mut auth = op.auth.to_vec();
        auth[0].root_invocation.sub_invocations =
            vec![fee_transfer(issuer.address(), FEE_DEST, 1)].try_into().expect("subs");
        op.auth = auth.try_into().expect("auth");
        assert!(check_deploy(&nested, &issuer, o).is_err(), "sub-invocation");
    }

    #[test]
    fn refuses_an_issue_that_differs_in_any_field() {
        let issuer = key(2);
        let intruder = key(9);
        let i = issuer.address();
        let with_arg = |index: usize, value: ScVal| {
            let mut args = issue_args(i);
            args[index] = value;
            issue_with(&issuer, args, vec![fee_transfer(i, FEE_DEST, 50_000_000)])
        };
        let fee = |transfer: SorobanAuthorizedInvocation| issue_with(&issuer, issue_args(i), vec![transfer]);
        let cases: Vec<(&str, TransactionEnvelope)> = vec![
            ("paid by another account", issue(&intruder)),
            ("another vault called", prepared(&issuer, OTHER_CONTRACT, "issue", issue_args(i))),
            ("other function", prepared(&issuer, VAULT, "batch_issue", issue_args(i))),
            ("another vc id", with_arg(0, string_arg("sup-other"))),
            ("empty payload", with_arg(1, string_arg(""))),
            ("payload too long", with_arg(1, string_arg(&"x".repeat(MAX_VC_DATA_BYTES + 1)))),
            ("payload not a string", with_arg(1, ScVal::Void)),
            ("another vault_contract", with_arg(2, address_arg(OTHER_CONTRACT))),
            ("another issuer", with_arg(3, address_arg(intruder.address()))),
            ("another issuer DID", with_arg(4, string_arg("did:stellar:testnet:other"))),
            ("missing argument", prepared(&issuer, VAULT, "issue", issue_args(i)[..4].to_vec())),
            ("fee above the cap", fee(fee_transfer(i, FEE_DEST, MAX_ISSUANCE_FEE_STROOPS + 1))),
            ("zero fee transfer", fee(fee_transfer(i, FEE_DEST, 0))),
            ("fee from another account", fee(fee_transfer(intruder.address(), FEE_DEST, 1))),
            (
                "fee in another token",
                fee(SorobanAuthorizedInvocation {
                    function: SorobanAuthorizedFunction::ContractFn(
                        invocation(&call_envelope(&issuer, OTHER_CONTRACT, "transfer", vec![address_arg(i), address_arg(FEE_DEST), i128_arg(1)], 1))
                            .expect("call")
                            .call
                            .clone(),
                    ),
                    sub_invocations: VecM::default(),
                }),
            ),
            (
                "two transfers",
                issue_with(&issuer, issue_args(i), vec![fee_transfer(i, FEE_DEST, 1), fee_transfer(i, FEE_DEST, 1)]),
            ),
        ];
        for (name, envelope) in cases {
            assert!(check_issue_tx(&envelope, &issuer).is_err(), "{name}");
        }

        // Something nested under the fee transfer.
        let mut deep = fee_transfer(i, FEE_DEST, 1);
        deep.sub_invocations = vec![fee_transfer(i, FEE_DEST, 1)].try_into().expect("subs");
        assert!(check_issue_tx(&fee(deep), &issuer).is_err(), "nested under the fee");
    }

    #[test]
    fn refuses_unsafe_envelopes() {
        let issuer = key(2);
        let intruder = key(9);

        let mut expensive = issue(&issuer);
        tx_mut(&mut expensive).fee = MAX_NETWORK_FEE_STROOPS + 1;
        assert!(check_issue_tx(&expensive, &issuer).is_err(), "network fee");
        // Observed real ACTA `issue` fee on testnet (~1.004 XLM) and the 3 XLM cap pass; above 3 XLM is refused.
        tx_mut(&mut expensive).fee = 10_038_911;
        assert_eq!(check_issue_tx(&expensive, &issuer), Ok(()), "observed ~1.004 XLM issue fee");
        tx_mut(&mut expensive).fee = MAX_NETWORK_FEE_STROOPS;
        assert_eq!(check_issue_tx(&expensive, &issuer), Ok(()), "3 XLM issue fee is fine");
        let owner = key(5);
        let mut deploy_fee = deploy(&issuer, owner.address());
        tx_mut(&mut deploy_fee).fee = MAX_NETWORK_FEE_STROOPS + 1;
        assert!(check_deploy(&deploy_fee, &issuer, owner.address()).is_err(), "deploy fee above 3 XLM");
        tx_mut(&mut deploy_fee).fee = MAX_NETWORK_FEE_STROOPS;
        assert_eq!(check_deploy(&deploy_fee, &issuer, owner.address()), Ok(()), "3 XLM deploy fee is fine");

        let mut forever = issue(&issuer);
        tx_mut(&mut forever).cond = Preconditions::Time(TimeBounds {
            min_time: TimePoint(0),
            max_time: TimePoint(0),
        });
        assert!(check_issue_tx(&forever, &issuer).is_err(), "no expiry");
        tx_mut(&mut forever).cond = Preconditions::None;
        assert!(check_issue_tx(&forever, &issuer).is_err(), "no time bounds");
        tx_mut(&mut forever).cond = Preconditions::Time(TimeBounds {
            min_time: TimePoint(0),
            max_time: TimePoint(EXPIRES_BY + 1),
        });
        assert!(check_issue_tx(&forever, &issuer).is_err(), "expires too late");

        let mut two_ops = issue(&issuer);
        let mut ops = tx_mut(&mut two_ops).operations.to_vec();
        ops.push(ops[0].clone());
        tx_mut(&mut two_ops).operations = ops.try_into().expect("ops");
        assert!(check_issue_tx(&two_ops, &issuer).is_err(), "two operations");

        let mut other_source = issue(&issuer);
        let mut ops = tx_mut(&mut other_source).operations.to_vec();
        ops[0].source_account = Some(stellar_xdr::MuxedAccount::Ed25519(stellar_xdr::Uint256(
            crate::stellar::account_public_key(intruder.address()).expect("key"),
        )));
        tx_mut(&mut other_source).operations = ops.try_into().expect("ops");
        assert!(check_issue_tx(&other_source, &issuer).is_err(), "operation source");

        let mut two_auth = issue(&issuer);
        let op = invoke_mut(&mut two_auth);
        let mut auth = op.auth.to_vec();
        auth.push(auth[0].clone());
        op.auth = auth.try_into().expect("auth");
        assert!(check_issue_tx(&two_auth, &issuer).is_err(), "two auth entries");

        let mut other_address_auth = issue(&issuer);
        let op = invoke_mut(&mut other_address_auth);
        let root = op.auth[0].root_invocation.clone();
        op.auth = vec![SorobanAuthorizationEntry {
            credentials: SorobanCredentials::Address(stellar_xdr::SorobanAddressCredentials {
                address: intruder.address().parse().expect("address"),
                nonce: 1,
                signature_expiration_ledger: 1,
                signature: ScVal::Void,
            }),
            root_invocation: root,
        }]
        .try_into()
        .expect("auth");
        assert!(check_issue_tx(&other_address_auth, &issuer).is_err(), "auth by another address");
    }

    /// Real unsigned `issue` XDR returned by `sandbox-api.acta.build` on
    /// testnet (2026-12-08) with network fee 10,038,911 stroops (~1.004 XLM)
    /// and a 5 XLM issuance fee transfer. Regression test: the old 1 XLM cap
    /// rejected live ACTA issuances.
    #[test]
    fn accepts_real_testnet_issue_xdr() {
        const REAL_ACTA_ISSUE_XDR: &str = "\
AAAAAgAAAACtcEC6wAMrEsoqwnD84Pmu10h74xjbFRA0uJPn/+ntYgCZLn8AXalzAAAAAgAAAAEAAAAAAAAAAAAAAABrGDlUAAAAAAAAAAEAAAAAAAAAGAAAAAAAAAABL+KBusSp/FWMVtBAo8oPQe3oMvRR2tIv8of6ARBZg7QAAAAFaXNzdWUAAAAAAAAFAAAADgAAADxzdXAtR0RKQ1dJWUhESkdBTEpEU1FBVVVOV0RVNDdZNFA3NDNOUkRTU05XTUFSWlNFMlVCRUpLSjJMNjcAAAAOAAAB4GFjdjI6RzBUZldGS0dkRXdaUFppaGJGMkRDVkpfV09fNlVqWmtCZUVZcWdIMUlYMEZiYlJPN0Y5aFJSNHhLRktFeC15TnBEN2ZwVjVrSmZ1Umg2NzZsa2NJZVdCVTZKc0NtWDJtUjZKek0tVEJQV2xzenJvSElVcWxGd0sxVlU5ZWNHOXhnT2xGYWdfVi1WSFhGU28wMGJDdEN4a19KeDdlLUZtWDlrWUJieUNKb1RTQkI1WTkzWVVQd1RBMjlqYlZfQ1I5S0djcDFkRnhKdHhkVGxmVG9wRWhqTnBwbXpaUHY3RnFFVVVYMmFwZ2xwUE1taHJXNnctZC11T0E4aDkyNkNUaEs0dXRKTmlXcGRwaWhiQUlYNmdldTBvSkZiRl9JeF94VmZDZDNPVUVDWnNTQ180MHdJWHhnQkNMdWl5cEh5cXhNU0c4LVBURTZFSk9kbkhPS3c0S1k5UFpRMDRha3hzQWZONzA5ZWxCbGNRcmEwY2gxSUd5dU9oSEcwWkRIMEszOWZfcWhLZGN0eTZtb0xyY3JuT1lVcU9ONFo1TkFZNTNpUzIydDRlNDlPMXpyRXV6RFJaUmZaVHpKdkJYY2pPWmtBVUg2ZXh2SENVWmRzNTNlLXJVM2k2SGVBWQAAABIAAAABL+KBusSp/FWMVtBAo8oPQe3oMvRR2tIv8of6ARBZg7QAAAASAAAAAAAAAACtcEC6wAMrEsoqwnD84Pmu10h74xjbFRA0uJPn/+ntYgAAAA4AAAAuZGlkOnN0ZWxsYXI6dGVzdG5ldDppZWd3cGlkcXdyaGVsbXhwaWtoZ3NpbWs3cQAAAAAAAQAAAAAAAAAAAAAAAS/igbrEqfxVjFbQQKPKD0Ht6DL0UdrSL/KH+gEQWYO0AAAABWlzc3VlAAAAAAAABQAAAA4AAAA8c3VwLUdESkNXSVlIREpHQUxKRFNRQVVVTldEVTQ3WTRQNzQzTlJEU1NOV01BUlpTRTJVQkVKS0oyTDY3AAAADgAAAeBhY3YyOkcwVGZXRktHZEV3WlBaaWhiRjJEQ1ZKX1dPXzZValprQmVFWXFnSDFJWDBGYmJSTzdGOWhSUjR4S0ZLRXgteU5wRDdmcFY1a0pmdVJoNjc2bGtjSWVXQlU2SnNDbVgybVI2SnpNLVRCUFdsc3pyb0hJVXFsRndLMVZVOWVjRzl4Z09sRmFnX1YtVkhYRlNvMDBiQ3RDeGtfSng3ZS1GbVg5a1lCYnlDSm9UU0JCNVk5M1lVUHdUQTI5amJWX0NSOUtHY3AxZEZ4SnR4ZFRsZlRvcEVoak5wcG16WlB2N0ZxRVVVWDJhcGdscFBNbWhyVzZ3LWQtdU9BOGg5MjZDVGhLNHV0Sk5pV3BkcGloYkFJWDZnZXUwb0pGYkZfSXhfeFZmQ2QzT1VFQ1pzU0NfNDB3SVh4Z0JDTHVpeXBIeXF4TVNHOC1QVEU2RUpPZG5IT0t3NEtZOVBaUTA0YWt4c0FmTjcwOWVsQmxjUXJhMGNoMUlHeXVPaEhHMFpESDBLMzlmX3FoS2RjdHk2bW9McmNybk9ZVXFPTjRaNU5BWTUzaVMyMnQ0ZTQ5TzF6ckV1ekRSWlJmWlR6SnZCWGNqT1prQVVINmV4dkhDVVpkczUzZS1yVTNpNkhlQVkAAAASAAAAAS/igbrEqfxVjFbQQKPKD0Ht6DL0UdrSL/KH+gEQWYO0AAAAEgAAAAAAAAAArXBAusADKxLKKsJw/OD5rtdIe+MY2xUQNLiT5//p7WIAAAAOAAAALmRpZDpzdGVsbGFyOnRlc3RuZXQ6aWVnd3BpZHF3cmhlbG14cGlraGdzaW1rN3EAAAAAAAEAAAAAAAAAAdeSi3LCcDzP6vfrn/TvTVBKVai5efybRQ6iyEK00c5hAAAACHRyYW5zZmVyAAAAAwAAABIAAAAAAAAAAK1wQLrAAysSyirCcPzg+a7XSHvjGNsVEDS4k+f/6e1iAAAAEgAAAAAAAAAAH/BQ2NQ01SDp1dmQGqcf1DLqgKEfcnTxuv4XXjYZ7nMAAAAKAAAAAAAAAAAAAAAAAvrwgAAAAAAAAAABAAAAAAAAAA0AAAAGAAAAAS/igbrEqfxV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";

        let envelope = decode_envelope(REAL_ACTA_ISSUE_XDR).expect("decode real ACTA XDR");
        assert_eq!(signature_count(&envelope), 0, "fixture must be unsigned");
        assert_eq!(fee(&envelope), Some(10_038_911));
        let token = xlm();
        let expected = ExpectedIssue {
            issuer: "GCWXAQF2YABSWEWKFLBHB7HA7GXNOSD34MMNWFIQGS4JHZ775HWWE75S",
            issuer_did: "did:stellar:testnet:iegwpidqwrhelmxpikhgsimk7q",
            vault: "CAX6FAN2YSU7YVMMK3IEBI6KB5A632BS6RI5VURP6KD7UAIQLGB3JQHZ",
            vc_id: "sup-GDJCWIYHDJGALJDSQAUUNWDU47Y4P743NRDSSNWMARZSE2UBEJKJ2L67",
            fee_token: &token,
            expires_by: 1_796_749_652,
        };
        assert_eq!(check_issue(&envelope, &expected), Ok(()));
    }
}
