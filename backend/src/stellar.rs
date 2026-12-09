//! Helpers for Stellar identifiers (addresses, RPC event ids and cursors) and
//! signed messages (SEP-53 and Cavos).

use std::str::FromStr;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use ring::digest::{digest, SHA256};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::Deserialize;
use stellar_xdr::{AccountId, PublicKey, ScAddress, Uint256};

/// Canonical strkey of an address (G... account or C... contract), or `None`
/// if `s` is not a valid address.
pub fn canonical_address(s: &str) -> Option<String> {
    ScAddress::from_str(s).ok().map(|a| a.to_string())
}

/// Raw ed25519 public key of a `G...` account address, or `None` for anything
/// else (contracts, muxed accounts, invalid strings).
pub fn account_public_key(address: &str) -> Option<[u8; 32]> {
    match ScAddress::from_str(address).ok()? {
        ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(key)))) => Some(key),
        _ => None,
    }
}

/// Prefix SEP-53 puts before the message bytes.
/// https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0053.md
const SEP53_PREFIX: &[u8] = b"Stellar Signed Message:\n";

/// The 32 bytes a SEP-53 wallet signs: `SHA256(prefix || utf8(message))`.
pub fn sep53_hash(message: &str) -> [u8; 32] {
    let mut payload = Vec::with_capacity(SEP53_PREFIX.len() + message.len());
    payload.extend_from_slice(SEP53_PREFIX);
    payload.extend_from_slice(message.as_bytes());
    let mut hash = [0u8; 32];
    hash.copy_from_slice(digest(&SHA256, &payload).as_ref());
    hash
}

/// Whether `signature` is a SEP-53 signature of `message` by the account
/// `address` (`signMessage` in Freighter and other SEP-43 wallets).
pub fn verify_signed_message(address: &str, message: &str, signature: &[u8; 64]) -> bool {
    let Some(key) = account_public_key(address) else {
        return false;
    };
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&sep53_hash(message), signature)
        .is_ok()
}

/// Prefix Cavos puts before a signed message (`signMessage` of `@cavos/kit`
/// 0.7.0, `src/signing.ts`): `"Cavos Signed Message:\n" + <length> + "\n"`,
/// where the length is the message's UTF-8 byte count in decimal.
const CAVOS_PREFIX: &str = "Cavos Signed Message:\n";

/// The bytes a Cavos account signs for `message`. Unlike SEP-53 they are
/// signed as they are, not hashed first.
pub fn cavos_message_bytes(message: &str) -> Vec<u8> {
    format!("{CAVOS_PREFIX}{}\n{message}", message.len()).into_bytes()
}

/// Whether `signature` is a Cavos signature of `message` by the account
/// `address`. A Cavos Stellar account is a `G...` account whose master key is
/// the control key that signs (`@cavos/kit` 0.7.0), so the account's own key
/// verifies it.
pub fn verify_cavos_message(address: &str, message: &str, signature: &[u8; 64]) -> bool {
    let Some(key) = account_public_key(address) else {
        return false;
    };
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&cavos_message_bytes(message), signature)
        .is_ok()
}

/// How a wallet signed a message. The scheme travels with the signature
/// (`scheme` in the request body) because the same bytes verify under only one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageScheme {
    /// SEP-53 (`signMessage` of Freighter and other SEP-43 wallets).
    #[default]
    Sep53,
    /// `signMessage` of a Cavos account.
    Cavos,
}

/// Whether `signature` is a `scheme` signature of `message` by the account
/// `address`. The one place that picks the verifier for a scheme.
pub fn verify_message(scheme: MessageScheme, address: &str, message: &str, signature: &[u8; 64]) -> bool {
    match scheme {
        MessageScheme::Sep53 => verify_signed_message(address, message, signature),
        MessageScheme::Cavos => verify_cavos_message(address, message, signature),
    }
}

/// A 64-byte ed25519 signature as wallets return it: base64 (Freighter, per
/// SEP-53) or hex (what SEP-43's text describes). `None` if it is neither.
pub fn decode_signature(s: &str) -> Option<[u8; 64]> {
    let s = s.trim();
    let bytes = match BASE64.decode(s) {
        Ok(bytes) if bytes.len() == 64 => bytes,
        _ => decode_hex(s)?,
    };
    bytes.try_into().ok()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Stellar RPC event ids (and `getEvents` cursors) look like
/// `0026206846473703424-0000000001`: a 19-digit TOID, a dash and a 10-digit
/// event index, both zero padded. The padding is what makes text ordering of
/// ids chronological, so the indexer rejects anything else.
pub fn is_event_id(s: &str) -> bool {
    match s.split_once('-') {
        Some((toid, index)) => {
            toid.len() == 19
                && index.len() == 10
                && toid.bytes().all(|b| b.is_ascii_digit())
                && index.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

/// Ledger sequence encoded in an event id or cursor (the TOID's high 32 bits).
pub fn ledger_of_cursor(cursor: &str) -> Option<u32> {
    let (toid, _) = cursor.split_once('-')?;
    let toid: u64 = toid.parse().ok()?;
    u32::try_from(toid >> 32).ok()
}

/// Cursor just before every event of `ledger`: `getEvents` resumes after a
/// cursor, and real event TOIDs in `ledger` all have a transaction order of
/// at least 1, so they sort after this one.
pub fn ledger_start_cursor(ledger: u32) -> String {
    format!("{:019}-{:010}", u64::from(ledger) << 32, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_start_cursor_round_trips() {
        let cursor = ledger_start_cursor(6_086_123);
        assert!(is_event_id(&cursor));
        assert_eq!(ledger_of_cursor(&cursor), Some(6_086_123));
        // Sorts before the first event of that ledger and after the previous ledger.
        let first_event = format!("{:019}-0000000000", (6_086_123u64 << 32) | (1 << 12));
        assert!(cursor < first_event);
        assert!(ledger_start_cursor(6_086_122) < cursor);
    }

    #[test]
    fn accepts_padded_event_ids() {
        assert!(is_event_id("0026206846473703424-0000000001"));
        assert!(!is_event_id("26206846473703424-1"));
        assert!(!is_event_id("0026206846473703424"));
        assert!(!is_event_id("002620684647370342a-0000000001"));
    }

    #[test]
    fn reads_ledger_from_cursor() {
        // ledger 6_086_123 << 32, transaction 1, operation 0
        let toid: u64 = (6_086_123u64 << 32) | (1 << 12);
        let cursor = format!("{toid:019}-0000000000");
        assert_eq!(ledger_of_cursor(&cursor), Some(6_086_123));
        assert_eq!(ledger_of_cursor("nope"), None);
    }

    #[test]
    fn rejects_invalid_addresses() {
        assert_eq!(canonical_address("not-an-address"), None);
    }

    // Test vector 1 of SEP-53 ("Hello, World!").
    const SEP53_ADDRESS: &str = "GBXFXNDLV4LSWA4VB7YIL5GBD7BVNR22SGBTDKMO2SBZZHDXSKZYCP7L";
    const SEP53_SIGNATURE_B64: &str =
        "fO5dbYhXUhBMhe6kId/cuVq/AfEnHRHEvsP8vXh03M1uLpi5e46yO2Q8rEBzu3feXQewcQE5GArp88u6ePK6BA==";
    const SEP53_SIGNATURE_HEX: &str = concat!(
        "7cee5d6d885752104c85eea421dfdcb95abf01f1271d11c4bec3fcbd7874dccd",
        "6e2e98b97b8eb23b643cac4073bb77de5d07b0710139180ae9f3cbba78f2ba04"
    );

    #[test]
    fn verifies_the_sep53_test_vector() {
        let signature = decode_signature(SEP53_SIGNATURE_B64).expect("base64 signature");
        assert!(verify_signed_message(SEP53_ADDRESS, "Hello, World!", &signature));
        assert!(!verify_signed_message(SEP53_ADDRESS, "Hello, World", &signature));
        assert_eq!(decode_signature(SEP53_SIGNATURE_HEX), Some(signature));
    }

    #[test]
    fn signature_of_another_account_does_not_verify() {
        let signature = decode_signature(SEP53_SIGNATURE_B64).expect("base64 signature");
        let other = "GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
        assert!(!verify_signed_message(other, "Hello, World!", &signature));
        // A contract address has no ed25519 key to check against.
        assert!(!verify_signed_message(
            "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG",
            "Hello, World!",
            &signature
        ));
    }

    // Generated with `Keypair.fromRawEd25519Seed(32 bytes of 7)` of
    // @stellar/stellar-sdk 16.4.1, signing SHA256(SEP-53 prefix + message)
    // and the Cavos prefixed bytes (`prefixedMessageBytes` of @cavos/kit 0.7.0).
    const VECTOR_ADDRESS: &str = "GDVEU3DD4KOFECV66VIHWEZOYX4ZKR3WV27L464SIIPOU2IUI3JCZA57";
    const VECTOR_MESSAGE: &str = "CoffeeOnChain exclusive access\nhandle:ana\nwallet:GDVEU3DD4KOFECV66VIHWEZOYX4ZKR3WV27L464SIIPOU2IUI3JCZA57\nts:1765000000";
    const VECTOR_SEP53: &str = "vrOgNIPehr3TcKgnll5/OoGmj+EaQrjXEzDH+Rum8coWWNPV2kXXyR+HfMnSDLGwkMCxjyfrN+wa/QplfHcDBA==";
    const VECTOR_CAVOS: &str = "RQFW+kJt8IFJUc2+axUaj+GRa58taIEn0yXy/uk/jHDHpfW9Go+vcb/vUerOndY7jBI51CnL48dG82sA4+WnCA==";
    /// Non-ASCII: the length in the Cavos prefix counts bytes, not characters.
    const VECTOR_CAVOS_UNICODE: &str = "Q0mcaA6aIXskLNQWdDvRz2uczHwm2CNgPR6u2NoTyzNWS+jA2ZHj/Lj/uTovmZaCxI1lOIu13v+LYzDqvkJcDQ==";

    #[test]
    fn verifies_generated_sep53_and_cavos_vectors() {
        let sep53 = decode_signature(VECTOR_SEP53).expect("sep53 signature");
        let cavos = decode_signature(VECTOR_CAVOS).expect("cavos signature");
        assert!(verify_signed_message(VECTOR_ADDRESS, VECTOR_MESSAGE, &sep53));
        assert!(verify_cavos_message(VECTOR_ADDRESS, VECTOR_MESSAGE, &cavos));
        // Each scheme's signature only verifies under its own scheme.
        assert!(!verify_cavos_message(VECTOR_ADDRESS, VECTOR_MESSAGE, &sep53));
        assert!(!verify_signed_message(VECTOR_ADDRESS, VECTOR_MESSAGE, &cavos));
        // Another message, or another account.
        assert!(!verify_cavos_message(VECTOR_ADDRESS, "CoffeeOnChain exclusive access", &cavos));
        assert!(!verify_cavos_message(SEP53_ADDRESS, VECTOR_MESSAGE, &cavos));

        let unicode = decode_signature(VECTOR_CAVOS_UNICODE).expect("cavos signature");
        assert_eq!(cavos_message_bytes("café ☕"), "Cavos Signed Message:\n9\ncafé ☕".as_bytes());
        assert!(verify_cavos_message(VECTOR_ADDRESS, "café ☕", &unicode));
    }

    #[test]
    fn verify_message_picks_the_verifier_of_the_scheme() {
        let sep53 = decode_signature(VECTOR_SEP53).expect("sep53 signature");
        let cavos = decode_signature(VECTOR_CAVOS).expect("cavos signature");
        assert!(verify_message(MessageScheme::Sep53, VECTOR_ADDRESS, VECTOR_MESSAGE, &sep53));
        assert!(verify_message(MessageScheme::Cavos, VECTOR_ADDRESS, VECTOR_MESSAGE, &cavos));
        assert!(!verify_message(MessageScheme::Sep53, VECTOR_ADDRESS, VECTOR_MESSAGE, &cavos));
        assert!(!verify_message(MessageScheme::Cavos, VECTOR_ADDRESS, VECTOR_MESSAGE, &sep53));
        // A body that does not say defaults to SEP-53.
        assert_eq!(MessageScheme::default(), MessageScheme::Sep53);
    }

    #[test]
    fn rejects_malformed_signatures() {
        assert_eq!(decode_signature(""), None);
        assert_eq!(decode_signature("not a signature"), None);
        // Valid base64 of the wrong length.
        assert_eq!(decode_signature("AAAA"), None);
        // Hex of the wrong length.
        assert_eq!(decode_signature(&SEP53_SIGNATURE_HEX[..126]), None);
    }
}
