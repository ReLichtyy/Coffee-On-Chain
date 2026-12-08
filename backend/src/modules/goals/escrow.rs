//! What a Trustless Work single-release escrow holds on-chain, read from its
//! storage, and the check that it is the escrow a goal asked for.
//!
//! Layout of the escrow contract (`Escrow`, `Roles`, `Flags`, `Milestone`,
//! `Trustline` in `contracts/escrow/src/storage/types.rs`, the same on the
//! `single-release-main` and `single-release-develop` branches of
//! https://github.com/Trustless-Work/trustlesswork-smart-contract-stellar):
//! a `#[contracttype]` struct stored under `DataKey::Escrow` in persistent
//! storage, encoded as a map with one symbol key per field.

use stellar_xdr::{ScMap, ScVal};

use crate::stellar_tx::{address_value, bool_value, i128_value, map_field, text_value, u32_value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscrowRoles {
    pub approver: String,
    pub service_provider: String,
    pub platform: String,
    pub release_signer: String,
    pub dispute_resolver: String,
    pub receiver: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscrowFlags {
    pub disputed: bool,
    pub released: bool,
    pub resolved: bool,
}

/// The escrow's configuration and state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscrowState {
    pub engagement_id: String,
    /// What `release_funds` pays, token units.
    pub amount: i128,
    /// Platform commission, basis points.
    pub platform_fee: u32,
    pub roles: EscrowRoles,
    pub flags: EscrowFlags,
    /// Token contract (`C...`).
    pub trustline: String,
    /// `approved` of each milestone, in order.
    pub milestones_approved: Vec<bool>,
}

/// The escrow plus the token balance it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscrowOnChain {
    pub escrow: EscrowState,
    /// Token units the escrow contract holds right now.
    pub balance: i128,
}

impl EscrowState {
    /// Decodes the stored `Escrow` struct. The error names the first field
    /// that is missing or has the wrong type.
    pub fn from_scval(value: &ScVal) -> Result<Self, String> {
        let escrow = as_map(value, "escrow")?;
        let roles = as_map(field(escrow, "roles")?, "roles")?;
        let flags = as_map(field(escrow, "flags")?, "flags")?;
        let trustline = as_map(field(escrow, "trustline")?, "trustline")?;
        let milestones = match field(escrow, "milestones")? {
            ScVal::Vec(Some(items)) => items
                .iter()
                .map(|m| bool_field(as_map(m, "milestone")?, "approved"))
                .collect::<Result<Vec<bool>, String>>()?,
            _ => return Err("milestones is not a vector".into()),
        };
        Ok(Self {
            engagement_id: text_field(escrow, "engagement_id")?,
            amount: i128_value(field(escrow, "amount")?).ok_or("amount is not an i128")?,
            platform_fee: u32_value(field(escrow, "platform_fee")?).ok_or("platform_fee is not a u32")?,
            roles: EscrowRoles {
                approver: address_field(roles, "approver")?,
                service_provider: address_field(roles, "service_provider")?,
                platform: address_field(roles, "platform")?,
                release_signer: address_field(roles, "release_signer")?,
                dispute_resolver: address_field(roles, "dispute_resolver")?,
                receiver: address_field(roles, "receiver")?,
            },
            flags: EscrowFlags {
                disputed: bool_field(flags, "disputed")?,
                released: bool_field(flags, "released")?,
                resolved: bool_field(flags, "resolved")?,
            },
            trustline: address_field(trustline, "address")?,
            milestones_approved: milestones,
        })
    }

    /// Whether every milestone is approved (what `release_funds` requires).
    pub fn all_approved(&self) -> bool {
        !self.milestones_approved.is_empty() && self.milestones_approved.iter().all(|a| *a)
    }
}

/// The escrow a goal asks Trustless Work to deploy (docs/decisiones/0011).
#[derive(Debug, Clone, Copy)]
pub struct ExpectedEscrow<'a> {
    /// `None` for goals prepared before the engagement id was stored.
    pub engagement_id: Option<&'a str>,
    pub creator: &'a str,
    pub platform: &'a str,
    pub dispute_resolver: &'a str,
    pub amount: i128,
    /// USDC token contract (`C...`).
    pub trustline: &'a str,
}

/// Every way `escrow` differs from what the goal asked for (empty when it
/// matches): roles, amount, commission, token, one milestone, and nothing
/// approved, disputed, released or resolved yet.
pub fn mismatches(escrow: &EscrowState, expected: &ExpectedEscrow<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            problems.push(what);
        }
    };
    let roles = &escrow.roles;
    for (name, got, want) in [
        ("approver", &roles.approver, expected.platform),
        ("release_signer", &roles.release_signer, expected.platform),
        ("platform", &roles.platform, expected.platform),
        ("dispute_resolver", &roles.dispute_resolver, expected.dispute_resolver),
        ("service_provider", &roles.service_provider, expected.creator),
        ("receiver", &roles.receiver, expected.creator),
    ] {
        check(got == want, format!("{name} is {got}, expected {want}"));
    }
    check(
        escrow.amount == expected.amount,
        format!("amount is {}, expected {}", escrow.amount, expected.amount),
    );
    check(escrow.platform_fee == 0, format!("platform_fee is {}, expected 0", escrow.platform_fee));
    check(
        escrow.trustline == expected.trustline,
        format!("trustline is {}, expected {}", escrow.trustline, expected.trustline),
    );
    check(
        escrow.milestones_approved.len() == 1,
        format!("has {} milestones, expected 1", escrow.milestones_approved.len()),
    );
    check(
        !escrow.milestones_approved.iter().any(|a| *a),
        "a milestone is already approved".into(),
    );
    check(escrow.flags == EscrowFlags::default(), format!("flags are {:?}, expected all false", escrow.flags));
    if let Some(engagement_id) = expected.engagement_id {
        check(
            escrow.engagement_id == engagement_id,
            format!("engagement_id is {:?}, expected {engagement_id:?}", escrow.engagement_id),
        );
    }
    problems
}

fn as_map<'a>(value: &'a ScVal, what: &str) -> Result<&'a ScMap, String> {
    match value {
        ScVal::Map(Some(map)) => Ok(map),
        _ => Err(format!("{what} is not a struct")),
    }
}

fn field<'a>(map: &'a ScMap, name: &str) -> Result<&'a ScVal, String> {
    map_field(map, name).ok_or_else(|| format!("{name} is missing"))
}

fn address_field(map: &ScMap, name: &str) -> Result<String, String> {
    address_value(field(map, name)?).ok_or_else(|| format!("{name} is not an address"))
}

fn bool_field(map: &ScMap, name: &str) -> Result<bool, String> {
    bool_value(field(map, name)?).ok_or_else(|| format!("{name} is not a bool"))
}

fn text_field(map: &ScMap, name: &str) -> Result<String, String> {
    text_value(field(map, name)?).ok_or_else(|| format!("{name} is not a string"))
}

#[cfg(test)]
pub mod test_support {
    //! The escrow as the contract stores it, for tests.

    use super::*;
    use crate::stellar_tx::test_support::{address_arg, i128_arg, string_arg, struct_val};

    /// The stored `Escrow` struct for `state`.
    pub fn escrow_val(state: &EscrowState) -> ScVal {
        let r = &state.roles;
        let milestones: Vec<ScVal> = state
            .milestones_approved
            .iter()
            .map(|approved| {
                struct_val(vec![
                    ("description", string_arg("Review en video")),
                    ("status", string_arg("pending")),
                    ("evidence", string_arg("")),
                    ("approved", ScVal::Bool(*approved)),
                ])
            })
            .collect();
        struct_val(vec![
            ("engagement_id", string_arg(&state.engagement_id)),
            ("title", string_arg("Cámara")),
            (
                "roles",
                struct_val(vec![
                    ("approver", address_arg(&r.approver)),
                    ("service_provider", address_arg(&r.service_provider)),
                    ("platform", address_arg(&r.platform)),
                    ("release_signer", address_arg(&r.release_signer)),
                    ("dispute_resolver", address_arg(&r.dispute_resolver)),
                    ("receiver", address_arg(&r.receiver)),
                ]),
            ),
            ("description", string_arg("Review en video")),
            ("amount", i128_arg(state.amount)),
            ("platform_fee", ScVal::U32(state.platform_fee)),
            ("milestones", ScVal::Vec(Some(milestones.try_into().expect("vec")))),
            (
                "flags",
                struct_val(vec![
                    ("disputed", ScVal::Bool(state.flags.disputed)),
                    ("released", ScVal::Bool(state.flags.released)),
                    ("resolved", ScVal::Bool(state.flags.resolved)),
                ]),
            ),
            ("trustline", struct_val(vec![("address", address_arg(&state.trustline))])),
            ("receiver_memo", ScVal::U32(0)),
        ])
    }

    /// A fresh escrow exactly as `expected` asks for.
    pub fn fresh(expected: &ExpectedEscrow<'_>) -> EscrowState {
        EscrowState {
            engagement_id: expected.engagement_id.unwrap_or("eng").to_string(),
            amount: expected.amount,
            platform_fee: 0,
            roles: EscrowRoles {
                approver: expected.platform.into(),
                service_provider: expected.creator.into(),
                platform: expected.platform.into(),
                release_signer: expected.platform.into(),
                dispute_resolver: expected.dispute_resolver.into(),
                receiver: expected.creator.into(),
            },
            flags: EscrowFlags::default(),
            trustline: expected.trustline.into(),
            milestones_approved: vec![false],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    const USDC_SAC: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";

    fn address(seed: u8) -> &'static str {
        let key = crate::stellar_tx::PlatformKey::from_seed(&[seed; 32]).expect("key");
        Box::leak(key.address().to_string().into_boxed_str())
    }

    fn expected() -> ExpectedEscrow<'static> {
        ExpectedEscrow {
            engagement_id: Some("coffeeonchain-ana-1"),
            creator: address(1),
            platform: address(2),
            dispute_resolver: address(3),
            amount: 500_000_000,
            trustline: USDC_SAC,
        }
    }

    #[test]
    fn decodes_the_stored_escrow() {
        let state = fresh(&expected());
        assert_eq!(EscrowState::from_scval(&escrow_val(&state)), Ok(state.clone()));
        assert!(mismatches(&state, &expected()).is_empty());
        assert!(!state.all_approved());

        let err = EscrowState::from_scval(&ScVal::U32(1)).expect_err("not a struct");
        assert!(err.contains("escrow"), "{err}");
    }

    #[test]
    fn reports_every_difference() {
        let mut state = fresh(&expected());
        state.roles.dispute_resolver = address(2).into();
        state.roles.receiver = address(2).into();
        state.amount += 1;
        state.platform_fee = 50;
        state.trustline = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG".into();
        state.flags.disputed = true;
        state.engagement_id = "other".into();
        let problems = mismatches(&state, &expected());
        for field in ["dispute_resolver", "receiver", "amount", "platform_fee", "trustline", "flags", "engagement_id"] {
            assert!(problems.iter().any(|p| p.starts_with(field)), "{field}: {problems:?}");
        }
        // Without a stored engagement id it is not compared.
        let legacy = ExpectedEscrow {
            engagement_id: None,
            ..expected()
        };
        assert!(!mismatches(&state, &legacy).iter().any(|p| p.starts_with("engagement_id")));

        let mut approved = fresh(&expected());
        approved.milestones_approved = vec![true, false];
        let problems = mismatches(&approved, &expected());
        assert_eq!(problems.len(), 2, "{problems:?}");
    }
}
