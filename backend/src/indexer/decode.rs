//! Decoding of the contract's events from the base64 XDR the RPC returns.
//!
//! Events emitted by `contracts/coffee/src/lib.rs` (`#[contractevent]`):
//! - `tip`: topics `[Symbol("tip"), Address creator, Address from]`,
//!   value `Map { amount: i128, coffees: u32, message: String }`.
//! - `register`: topics `[Symbol("register"), Address creator]`,
//!   value `Map { handle: String, price: i128 }`.
//!
//! TODO: `set_price` emits no event, so a price change is invisible here and
//! `creators.price` keeps the registration price. Fix by emitting an event
//! from the contract or by reading `creator(owner)` from the contract.

use stellar_xdr::{Limits, ReadXdr, ScMap, ScVal};
use thiserror::Error;

use crate::modules::creators::model::NewCreator;
use crate::modules::tips::model::NewTip;
use crate::stellar::is_event_id;

/// Same depth limit the RPC client uses when it decodes events.
const XDR_DEPTH_LIMIT: u32 = 500;

/// The fields of an RPC event the decoder needs, independent of the RPC
/// client types so tests can build them directly.
#[derive(Debug, Clone, Copy)]
pub struct RawEvent<'a> {
    pub id: &'a str,
    pub ledger: u32,
    pub ledger_closed_at: &'a str,
    pub tx_hash: Option<&'a str>,
    pub topics: &'a [String],
    pub value: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractEvent {
    Tip(NewTip),
    Register(NewCreator),
    /// An event this indexer does not handle, by its first topic.
    Ignored { name: String },
}

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("event id {0:?} is not a padded RPC event id")]
    BadEventId(String),
    #[error("{what} is not valid XDR: {source}")]
    Xdr {
        what: &'static str,
        #[source]
        source: stellar_xdr::Error,
    },
    #[error("unexpected event shape: {0}")]
    Shape(String),
}

/// Decodes one event.
///
/// - An event whose name (first topic) is not one this indexer stores is
///   `Ignored`; the rest of it is not inspected.
/// - Everything else that does not match the expected shape is an error: a bad
///   event id, a first topic that is not a symbol (no way to tell which event
///   it is), or a malformed `tip` / `register`. The caller must not skip it.
pub fn decode(raw: &RawEvent<'_>) -> Result<ContractEvent, DecodeError> {
    if !is_event_id(raw.id) {
        return Err(DecodeError::BadEventId(raw.id.to_string()));
    }
    let name = match raw.topics.first().map(|t| parse_scval(t, "topic")).transpose()? {
        Some(ScVal::Symbol(s)) => s.to_utf8_string_lossy(),
        Some(other) => return Err(DecodeError::Shape(format!("first topic is not a symbol: {other:?}"))),
        None => return Err(DecodeError::Shape("event has no topics".into())),
    };
    if name != "tip" && name != "register" {
        return Ok(ContractEvent::Ignored { name });
    }

    let topics = raw
        .topics
        .iter()
        .map(|t| parse_scval(t, "topic"))
        .collect::<Result<Vec<_>, _>>()?;
    if name == "tip" {
        decode_tip(raw, &topics).map(ContractEvent::Tip)
    } else {
        decode_register(raw, &topics).map(ContractEvent::Register)
    }
}

fn decode_tip(raw: &RawEvent<'_>, topics: &[ScVal]) -> Result<NewTip, DecodeError> {
    let [_, creator, from] = topics else {
        return Err(DecodeError::Shape(format!("tip has {} topics, expected 3", topics.len())));
    };
    let value = parse_scval(raw.value, "value")?;
    let map = as_map(&value)?;
    // Messages are user text: keep the tip even if it is not valid UTF-8.
    let message = match field(map, "message")? {
        ScVal::String(s) => s.to_utf8_string_lossy(),
        other => return Err(DecodeError::Shape(format!("message is not a string: {other:?}"))),
    };
    let tx_hash = match raw.tx_hash {
        Some(hash) => hash.to_string(),
        None => {
            tracing::warn!(event_id = raw.id, "tip event without txHash, storing an empty hash");
            String::new()
        }
    };
    Ok(NewTip {
        event_id: raw.id.to_string(),
        creator: as_address(creator, "creator")?,
        supporter: as_address(from, "from")?,
        amount: as_i128(field(map, "amount")?, "amount")?,
        coffees: as_u32(field(map, "coffees")?, "coffees")?,
        message,
        ledger: raw.ledger,
        closed_at: raw.ledger_closed_at.to_string(),
        tx_hash,
    })
}

fn decode_register(raw: &RawEvent<'_>, topics: &[ScVal]) -> Result<NewCreator, DecodeError> {
    let [_, creator] = topics else {
        return Err(DecodeError::Shape(format!("register has {} topics, expected 2", topics.len())));
    };
    let value = parse_scval(raw.value, "value")?;
    let map = as_map(&value)?;
    let handle = match field(map, "handle")? {
        ScVal::String(s) => s
            .to_utf8_string()
            .map_err(|source| DecodeError::Xdr { what: "handle", source })?,
        other => return Err(DecodeError::Shape(format!("handle is not a string: {other:?}"))),
    };
    Ok(NewCreator {
        owner: as_address(creator, "creator")?,
        handle,
        price: as_i128(field(map, "price")?, "price")?,
        event_id: raw.id.to_string(),
        ledger: raw.ledger,
        registered_at: raw.ledger_closed_at.to_string(),
    })
}

fn parse_scval(b64: &str, what: &'static str) -> Result<ScVal, DecodeError> {
    ScVal::from_xdr_base64(b64, Limits::depth(XDR_DEPTH_LIMIT)).map_err(|source| DecodeError::Xdr { what, source })
}

fn as_map(value: &ScVal) -> Result<&ScMap, DecodeError> {
    match value {
        ScVal::Map(Some(map)) => Ok(map),
        other => Err(DecodeError::Shape(format!("value is not a map: {other:?}"))),
    }
}

fn field<'m>(map: &'m ScMap, key: &str) -> Result<&'m ScVal, DecodeError> {
    map.iter()
        .find(|entry| matches!(&entry.key, ScVal::Symbol(s) if s.to_utf8_string_lossy() == key))
        .map(|entry| &entry.val)
        .ok_or_else(|| DecodeError::Shape(format!("missing field {key:?}")))
}

fn as_address(value: &ScVal, what: &str) -> Result<String, DecodeError> {
    match value {
        ScVal::Address(address) => Ok(address.to_string()),
        other => Err(DecodeError::Shape(format!("{what} is not an address: {other:?}"))),
    }
}

fn as_i128(value: &ScVal, what: &str) -> Result<i128, DecodeError> {
    match value {
        ScVal::I128(parts) => Ok(i128::from(parts)),
        other => Err(DecodeError::Shape(format!("{what} is not an i128: {other:?}"))),
    }
}

fn as_u32(value: &ScVal, what: &str) -> Result<u32, DecodeError> {
    match value {
        ScVal::U32(n) => Ok(*n),
        other => Err(DecodeError::Shape(format!("{what} is not a u32: {other:?}"))),
    }
}

#[cfg(test)]
mod tests {
    use stellar_xdr::{
        AccountId, ContractId, Hash, PublicKey, ScAddress, ScMapEntry, ScString, ScSymbol, Uint256, WriteXdr,
    };

    use super::*;

    const EVENT_ID: &str = "0026139316408467456-0000000001";
    const CLOSED_AT: &str = "2026-12-07T12:00:00Z";

    fn b64(value: &ScVal) -> String {
        value.to_xdr_base64(Limits::none()).expect("encode XDR")
    }

    fn symbol(s: &str) -> ScVal {
        ScVal::Symbol(ScSymbol(s.try_into().expect("symbol")))
    }

    fn string(s: &str) -> ScVal {
        ScVal::String(ScString(s.try_into().expect("string")))
    }

    fn account(byte: u8) -> ScAddress {
        ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256([byte; 32]))))
    }

    /// Map entries sorted by key, as the host emits them.
    fn map(entries: Vec<(&str, ScVal)>) -> ScVal {
        let entries: Vec<ScMapEntry> = entries
            .into_iter()
            .map(|(key, val)| ScMapEntry { key: symbol(key), val })
            .collect();
        ScVal::Map(Some(ScMap(entries.try_into().expect("map entries"))))
    }

    fn raw<'a>(topics: &'a [String], value: &'a str) -> RawEvent<'a> {
        RawEvent {
            id: EVENT_ID,
            ledger: 6_086_500,
            ledger_closed_at: CLOSED_AT,
            tx_hash: Some("abc123"),
            topics,
            value,
        }
    }

    #[test]
    fn decodes_tip() {
        let creator = account(1);
        let from = account(2);
        let topics = vec![
            b64(&symbol("tip")),
            b64(&ScVal::Address(creator.clone())),
            b64(&ScVal::Address(from.clone())),
        ];
        let amount: i128 = 25_000_000;
        let value = b64(&map(vec![
            ("amount", ScVal::from(amount)),
            ("coffees", ScVal::U32(2)),
            ("message", string("gracias!")),
        ]));

        let event = decode(&raw(&topics, &value)).expect("decode tip");
        assert_eq!(
            event,
            ContractEvent::Tip(NewTip {
                event_id: EVENT_ID.into(),
                creator: creator.to_string(),
                supporter: from.to_string(),
                amount,
                coffees: 2,
                message: "gracias!".into(),
                ledger: 6_086_500,
                closed_at: CLOSED_AT.into(),
                tx_hash: "abc123".into(),
            })
        );
        assert!(creator.to_string().starts_with('G'));
    }

    #[test]
    fn decodes_register() {
        let creator = account(3);
        let topics = vec![b64(&symbol("register")), b64(&ScVal::Address(creator.clone()))];
        let value = b64(&map(vec![("handle", string("ana_dev")), ("price", ScVal::from(10_000_000i128))]));

        let event = decode(&raw(&topics, &value)).expect("decode register");
        assert_eq!(
            event,
            ContractEvent::Register(NewCreator {
                owner: creator.to_string(),
                handle: "ana_dev".into(),
                price: 10_000_000,
                event_id: EVENT_ID.into(),
                ledger: 6_086_500,
                registered_at: CLOSED_AT.into(),
            })
        );
    }

    #[test]
    fn decodes_contract_address_topics() {
        let contract = ScAddress::Contract(ContractId(Hash([9; 32])));
        let topics = vec![
            b64(&symbol("tip")),
            b64(&ScVal::Address(contract.clone())),
            b64(&ScVal::Address(account(4))),
        ];
        let value = b64(&map(vec![
            ("amount", ScVal::from(1i128)),
            ("coffees", ScVal::U32(1)),
            ("message", string("")),
        ]));
        let ContractEvent::Tip(tip) = decode(&raw(&topics, &value)).expect("decode") else {
            panic!("expected a tip");
        };
        assert!(tip.creator.starts_with('C'));
    }

    #[test]
    fn ignores_other_events() {
        let topics = vec![b64(&symbol("set_price"))];
        let value = b64(&ScVal::Void);
        assert_eq!(
            decode(&raw(&topics, &value)).expect("decode"),
            ContractEvent::Ignored { name: "set_price".into() }
        );
    }

    #[test]
    fn unknown_event_is_ignored_whatever_its_other_parts() {
        // Only the name decides: an event we do not index is skipped even if
        // its other topics or value would not decode.
        let topics = vec![b64(&symbol("goal_funded")), "not base64 xdr".to_string()];
        assert_eq!(
            decode(&raw(&topics, "not base64 xdr")).expect("decode"),
            ContractEvent::Ignored { name: "goal_funded".into() }
        );
    }

    #[test]
    fn rejects_malformed_events() {
        let topics = vec![b64(&symbol("tip")), b64(&ScVal::Address(account(1)))];
        let value = b64(&ScVal::Void);
        assert!(matches!(decode(&raw(&topics, &value)), Err(DecodeError::Shape(_))));

        let topics = vec!["not base64 xdr".to_string()];
        assert!(matches!(decode(&raw(&topics, &value)), Err(DecodeError::Xdr { .. })));

        let topics = vec![b64(&symbol("tip"))];
        let mut bad_id = raw(&topics, &value);
        bad_id.id = "1-1";
        assert!(matches!(decode(&bad_id), Err(DecodeError::BadEventId(_))));
    }

    #[test]
    fn missing_map_field_is_an_error() {
        let topics = vec![
            b64(&symbol("tip")),
            b64(&ScVal::Address(account(1))),
            b64(&ScVal::Address(account(2))),
        ];
        let value = b64(&map(vec![("amount", ScVal::from(1i128)), ("coffees", ScVal::U32(1))]));
        assert!(matches!(decode(&raw(&topics, &value)), Err(DecodeError::Shape(_))));
    }
}
