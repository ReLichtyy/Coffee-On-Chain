//! Helpers for Stellar identifiers: addresses, RPC event ids and cursors.

use std::str::FromStr;

use stellar_xdr::ScAddress;

/// Canonical strkey of an address (G... account or C... contract), or `None`
/// if `s` is not a valid address.
pub fn canonical_address(s: &str) -> Option<String> {
    ScAddress::from_str(s).ok().map(|a| a.to_string())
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
}
