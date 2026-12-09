//! Off-chain creator profile (docs/decisiones/0010): the fields, their
//! validation and the message the owner signs to change them.

use serde::Deserialize;

use crate::error::ApiError;
use crate::stellar::MessageScheme;

pub const DISPLAY_NAME_MAX: usize = 50;
pub const BIO_MAX: usize = 280;
pub const AVATAR_URL_MAX: usize = 500;
/// How far in the past the signed timestamp may be from the server clock.
pub const SIGNATURE_WINDOW_SECS: i64 = 5 * 60;
/// How far in the future the signed timestamp may be: only clock drift. A
/// signature dated later would stay valid (and replayable) for longer than
/// the window.
pub const SIGNATURE_MAX_AHEAD_SECS: i64 = 60;
/// Largest `PUT /api/creators/{handle}/profile` body the server reads. The
/// largest valid profile, fully `\u`-escaped, stays well under it.
pub const PROFILE_BODY_MAX: usize = 8 * 1024;

/// First line of every signed profile update.
const MESSAGE_TITLE: &str = "CoffeeOnChain profile update";

/// A stored profile. `None` means the creator left the field empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
}

/// Body of `PUT /api/creators/{handle}/profile`. Missing, `null` and blank
/// fields all mean "empty".
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileUpdate {
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    /// Unix seconds when the owner signed.
    pub timestamp: i64,
    /// How `signature` was made. Missing means SEP-53, what clients sent before Cavos could sign.
    #[serde(default)]
    pub scheme: MessageScheme,
    /// Signature of [`signed_message`] under `scheme`, base64 (or hex).
    pub signature: String,
}

impl ProfileUpdate {
    /// Trims every field, turns blank into `None` and checks the limits.
    /// The signed message is built from this normalized profile.
    pub fn profile(&self) -> Result<Profile, ApiError> {
        let display_name = normalize(self.display_name.as_deref());
        if let Some(name) = &display_name {
            check_len("displayName", name, DISPLAY_NAME_MAX).map_err(invalid)?;
            check_single_line("displayName", name).map_err(invalid)?;
            check_no_format_chars("displayName", name).map_err(invalid)?;
            // The page shows the name where the `@handle` used to be: a name
            // that looks like a handle could pass for another creator's page.
            if name.starts_with(['@', '\u{FF20}', '\u{FE6B}']) {
                return Err(invalid("displayName cannot start with @ (it would look like a handle)"));
            }
        }

        let bio = normalize(self.bio.as_deref());
        if let Some(bio) = &bio {
            check_len("bio", bio, BIO_MAX).map_err(invalid)?;
            check_multiline_text("bio", bio).map_err(invalid)?;
        }

        let avatar_url = normalize(self.avatar_url.as_deref());
        if let Some(url) = &avatar_url {
            check_len("avatarUrl", url, AVATAR_URL_MAX).map_err(invalid)?;
            check_https_url("avatarUrl", url).map_err(invalid)?;
        }

        Ok(Profile {
            display_name,
            bio,
            avatar_url,
        })
    }
}

/// The exact text the owner signs (SEP-53 or Cavos) to save `profile` on `handle`.
/// Lines joined with `\n`, no trailing newline; empty fields are empty after
/// the colon. `bio` goes last because it is the only field that may contain
/// line breaks, so every message maps to exactly one profile.
///
/// Mirrored by `profileMessage` in `frontend/src/services/profile.ts`: change
/// both together or every signature fails.
pub fn signed_message(handle: &str, profile: &Profile, timestamp: i64) -> String {
    let field = |v: &Option<String>| v.clone().unwrap_or_default();
    format!(
        "{MESSAGE_TITLE}\nhandle:{handle}\nname:{}\navatar:{}\nts:{timestamp}\nbio:{}",
        field(&profile.display_name),
        field(&profile.avatar_url),
        field(&profile.bio),
    )
}

/// Rejects a timestamp more than [`SIGNATURE_WINDOW_SECS`] before `now` or
/// more than [`SIGNATURE_MAX_AHEAD_SECS`] after it (all unix seconds).
pub fn check_fresh(timestamp: i64, now: i64) -> Result<(), ApiError> {
    // i128: no overflow for any pair of i64.
    let ahead = i128::from(timestamp) - i128::from(now);
    if ahead < -i128::from(SIGNATURE_WINDOW_SECS) {
        return Err(ApiError::StaleSignature(format!(
            "timestamp {timestamp} is more than {SIGNATURE_WINDOW_SECS} seconds before the server clock ({now})"
        )));
    }
    if ahead > i128::from(SIGNATURE_MAX_AHEAD_SECS) {
        return Err(ApiError::StaleSignature(format!(
            "timestamp {timestamp} is more than {SIGNATURE_MAX_AHEAD_SECS} seconds after the server clock ({now})"
        )));
    }
    Ok(())
}

/// Trims `value` and turns blank into `None`. Signed messages are built from
/// the normalized fields (profile and rewards alike).
pub(super) fn normalize(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::InvalidProfile(message.into())
}

// The checks below return the problem as text; each caller wraps it in its
// own error (`invalid_profile`, `invalid_rewards`).

/// At most `max` characters (not bytes).
pub(super) fn check_len(field: &str, value: &str, max: usize) -> Result<(), String> {
    let len = value.chars().count();
    if len > max {
        return Err(format!("{field} has {len} characters (at most {max})"));
    }
    Ok(())
}

fn check_single_line(field: &str, value: &str) -> Result<(), String> {
    if value.chars().any(char::is_control) {
        return Err(format!("{field} has line breaks or control characters"));
    }
    Ok(())
}

/// Text that may span lines: line breaks are fine; other control characters
/// and invisible formatting characters are not.
pub(super) fn check_multiline_text(field: &str, value: &str) -> Result<(), String> {
    if value.chars().any(|c| c.is_control() && c != '\n') {
        return Err(format!("{field} has control characters (only line breaks are allowed)"));
    }
    check_no_format_chars(field, value)
}

/// Rejects invisible formatting characters (Unicode category Cf: zero-width
/// spaces and joiners, bidi overrides such as U+202E, BOM, ...). They let a
/// name render as something other than what it contains.
fn check_no_format_chars(field: &str, value: &str) -> Result<(), String> {
    if let Some(c) = value.chars().find(|&c| is_format_char(c)) {
        return Err(format!("{field} has an invisible formatting character (U+{:04X})", u32::from(c)));
    }
    Ok(())
}

/// Unicode general category Cf (format), as of Unicode 15.1. Also used by
/// the goals module for the texts a goal publishes.
pub(crate) fn is_format_char(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// An `https://` URL with a host and no spaces or control characters.
pub(super) fn check_https_url(field: &str, url: &str) -> Result<(), String> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(format!("{field} must start with https://"));
    };
    if rest.is_empty() || rest.starts_with('/') {
        return Err(format!("{field} has no host"));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{field} has spaces or control characters"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(name: Option<&str>, bio: Option<&str>, avatar: Option<&str>) -> ProfileUpdate {
        ProfileUpdate {
            display_name: name.map(Into::into),
            bio: bio.map(Into::into),
            avatar_url: avatar.map(Into::into),
            timestamp: 0,
            scheme: MessageScheme::default(),
            signature: String::new(),
        }
    }

    fn invalid_message(err: ApiError) -> String {
        match err {
            ApiError::InvalidProfile(m) => m,
            other => panic!("expected InvalidProfile, got {other:?}"),
        }
    }

    #[test]
    fn trims_and_turns_blank_into_none() {
        let profile = update(Some("  Ana  "), Some("   "), None).profile().expect("valid");
        assert_eq!(
            profile,
            Profile {
                display_name: Some("Ana".into()),
                bio: None,
                avatar_url: None
            }
        );
    }

    #[test]
    fn enforces_length_limits_in_characters() {
        // 50 multi-byte characters fit: limits count characters, not bytes.
        assert!(update(Some(&"é".repeat(50)), None, None).profile().is_ok());
        let err = update(Some(&"a".repeat(51)), None, None).profile().expect_err("too long");
        assert!(invalid_message(err).contains("displayName"));

        assert!(update(None, Some(&"b".repeat(280)), None).profile().is_ok());
        assert!(update(None, Some(&"b".repeat(281)), None).profile().is_err());

        let long_url = format!("https://x.example/{}", "a".repeat(500));
        assert!(update(None, None, Some(&long_url)).profile().is_err());
    }

    #[test]
    fn avatar_must_be_https() {
        assert!(update(None, None, Some("https://cdn.example/a.png")).profile().is_ok());
        for bad in [
            "http://cdn.example/a.png",
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "https://",
            "https:///a.png",
            "https://cdn.example/a b.png",
        ] {
            assert!(update(None, None, Some(bad)).profile().is_err(), "{bad}");
        }
    }

    #[test]
    fn name_is_one_line_and_bio_may_have_line_breaks() {
        assert!(update(Some("Ana\nbio:x"), None, None).profile().is_err());
        assert!(update(None, Some("line one\nline two"), None).profile().is_ok());
        assert!(update(None, Some("tab\there"), None).profile().is_err());
        assert!(update(None, Some("cr\r\nlf"), None).profile().is_err());
    }

    #[test]
    fn name_cannot_pass_for_a_handle() {
        for bad in ["@ana", "  @ana", "\u{FF20}ana", "\u{FE6B}ana"] {
            let err = update(Some(bad), None, None).profile().expect_err(bad);
            assert!(invalid_message(err).contains('@'), "{bad}");
        }
        // An @ inside the name is fine.
        assert!(update(Some("Ana @ San José"), None, None).profile().is_ok());
    }

    #[test]
    fn rejects_invisible_formatting_characters() {
        // U+202E (right-to-left override) makes "ana\u{202E}gnp.exe" render reversed.
        for c in ['\u{202E}', '\u{200B}', '\u{200D}', '\u{2066}', '\u{FEFF}', '\u{00AD}', '\u{E0041}'] {
            let text = format!("Ana{c}x");
            let err = update(Some(&text), None, None).profile().expect_err("name");
            assert!(invalid_message(err).contains("displayName"), "{c:?}");
            let err = update(None, Some(&text), None).profile().expect_err("bio");
            assert!(invalid_message(err).contains("bio"), "{c:?}");
        }
        assert!(update(Some("Ana Pérez \u{2615}"), Some("Café y código."), None).profile().is_ok());
    }

    #[test]
    fn signed_message_format() {
        let profile = Profile {
            display_name: Some("Ana".into()),
            bio: Some("Hola\nmundo".into()),
            avatar_url: None,
        };
        assert_eq!(
            signed_message("ana", &profile, 1_765_000_000),
            "CoffeeOnChain profile update\nhandle:ana\nname:Ana\navatar:\nts:1765000000\nbio:Hola\nmundo"
        );
    }

    #[test]
    fn freshness_window() {
        let now = 1_765_000_000;
        assert!(check_fresh(now, now).is_ok());
        assert!(check_fresh(now - SIGNATURE_WINDOW_SECS, now).is_ok());
        assert!(matches!(check_fresh(now - SIGNATURE_WINDOW_SECS - 1, now), Err(ApiError::StaleSignature(_))));
        // The future only allows clock drift.
        assert!(check_fresh(now + 30, now).is_ok());
        assert!(check_fresh(now + SIGNATURE_MAX_AHEAD_SECS, now).is_ok());
        assert!(matches!(check_fresh(now + SIGNATURE_MAX_AHEAD_SECS + 1, now), Err(ApiError::StaleSignature(_))));
        assert!(matches!(check_fresh(now + 120, now), Err(ApiError::StaleSignature(_))));
        assert!(check_fresh(i64::MIN, now).is_err());
        assert!(check_fresh(i64::MAX, now).is_err());
    }
}
