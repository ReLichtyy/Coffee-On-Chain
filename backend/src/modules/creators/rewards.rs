//! Supporter rewards a creator sets up (docs/decisiones/0012): how many tips
//! make a wallet a supporter, and the exclusive text and link that the
//! supporter credential unlocks. Off-chain, edited only with the owner's
//! signed message, like the profile (docs/decisiones/0010).

use serde::{Deserialize, Serialize};

use super::profile::{check_https_url, check_len, check_multiline_text, normalize};
use crate::error::ApiError;
use crate::stellar::MessageScheme;

/// Tips asked of a supporter when the creator never set a number.
pub const DEFAULT_THRESHOLD: u32 = 3;
pub const THRESHOLD_MAX: u32 = 1000;
pub const EXCLUSIVE_TEXT_MAX: usize = 1000;
pub const EXCLUSIVE_URL_MAX: usize = 300;
/// Largest `PUT /api/creators/{handle}/rewards` body the server reads. The
/// largest valid update, fully `\u`-escaped, stays under it.
pub const REWARDS_BODY_MAX: usize = 16 * 1024;

/// First line of every signed rewards update.
const MESSAGE_TITLE: &str = "CoffeeOnChain rewards update";

/// A creator's rewards. `None` means the field is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewards {
    /// Tips (not coffees, not amount) a wallet must have given the creator.
    pub threshold: u32,
    pub exclusive_text: Option<String>,
    pub exclusive_url: Option<String>,
}

impl Default for Rewards {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            exclusive_text: None,
            exclusive_url: None,
        }
    }
}

impl Rewards {
    /// Whether the credential unlocks anything.
    pub fn has_exclusive(&self) -> bool {
        self.exclusive_text.is_some() || self.exclusive_url.is_some()
    }

    /// What anyone may read about them: never the exclusive content.
    pub fn summary(&self) -> RewardsSummary {
        RewardsSummary {
            supporter_threshold: self.threshold,
            has_exclusive: self.has_exclusive(),
        }
    }
}

/// `{ supporterThreshold, hasExclusive }`: the response of
/// `PUT /api/creators/{handle}/rewards`, and part of the creator JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RewardsSummary {
    pub supporter_threshold: u32,
    pub has_exclusive: bool,
}

/// Body of `PUT /api/creators/{handle}/rewards`. Missing, `null` and blank
/// text or URL mean "empty".
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RewardsUpdate {
    pub threshold: i64,
    #[serde(default)]
    pub exclusive_text: Option<String>,
    #[serde(default)]
    pub exclusive_url: Option<String>,
    /// Unix seconds when the owner signed.
    pub ts: i64,
    /// How `signature` was made. Missing means SEP-53, what clients sent before Cavos could sign.
    #[serde(default)]
    pub scheme: MessageScheme,
    /// Signature of [`signed_message`] under `scheme`, base64 (or hex).
    pub signature: String,
}

impl RewardsUpdate {
    /// Trims the text and the URL, turns blank into `None` and checks the
    /// limits. The signed message is built from these normalized rewards.
    pub fn rewards(&self) -> Result<Rewards, ApiError> {
        let threshold = u32::try_from(self.threshold)
            .ok()
            .filter(|n| (1..=THRESHOLD_MAX).contains(n))
            .ok_or_else(|| invalid(format!("threshold must be between 1 and {THRESHOLD_MAX}")))?;

        let exclusive_text = normalize(self.exclusive_text.as_deref());
        if let Some(text) = &exclusive_text {
            check_len("exclusiveText", text, EXCLUSIVE_TEXT_MAX).map_err(invalid)?;
            check_multiline_text("exclusiveText", text).map_err(invalid)?;
        }

        let exclusive_url = normalize(self.exclusive_url.as_deref());
        if let Some(url) = &exclusive_url {
            check_len("exclusiveUrl", url, EXCLUSIVE_URL_MAX).map_err(invalid)?;
            check_https_url("exclusiveUrl", url).map_err(invalid)?;
        }

        Ok(Rewards {
            threshold,
            exclusive_text,
            exclusive_url,
        })
    }
}

/// The exact text the owner signs (SEP-53 or Cavos) to save `rewards` on `handle`.
/// Lines joined with `\n`, no trailing newline; empty fields are empty after
/// the colon. `text` goes last because it is the only field that may contain
/// line breaks, so every message maps to exactly one update. The frontend
/// signs the trimmed text and URL, the values saved.
pub fn signed_message(handle: &str, rewards: &Rewards, ts: i64) -> String {
    format!(
        "{MESSAGE_TITLE}\nhandle:{handle}\nthreshold:{}\nurl:{}\nts:{ts}\ntext:{}",
        rewards.threshold,
        rewards.exclusive_url.as_deref().unwrap_or_default(),
        rewards.exclusive_text.as_deref().unwrap_or_default(),
    )
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::InvalidRewards(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(threshold: i64, text: Option<&str>, url: Option<&str>) -> RewardsUpdate {
        RewardsUpdate {
            threshold,
            exclusive_text: text.map(Into::into),
            exclusive_url: url.map(Into::into),
            ts: 0,
            scheme: MessageScheme::default(),
            signature: String::new(),
        }
    }

    fn invalid_message(err: ApiError) -> String {
        match err {
            ApiError::InvalidRewards(m) => m,
            other => panic!("expected InvalidRewards, got {other:?}"),
        }
    }

    #[test]
    fn threshold_is_between_1_and_1000() {
        for ok in [1, 3, 1000] {
            assert_eq!(update(ok, None, None).rewards().expect("valid").threshold, u32::try_from(ok).expect("u32"));
        }
        for bad in [0, -1, 1001, i64::MAX, i64::MIN] {
            let err = update(bad, None, None).rewards().expect_err("out of range");
            assert!(invalid_message(err).contains("threshold"), "{bad}");
        }
    }

    #[test]
    fn text_and_url_are_trimmed_and_checked() {
        let rewards = update(3, Some("  Hola\nsupporter  "), Some("   ")).rewards().expect("valid");
        assert_eq!(rewards.exclusive_text.as_deref(), Some("Hola\nsupporter"));
        assert_eq!(rewards.exclusive_url, None);
        assert!(rewards.has_exclusive());
        assert!(!Rewards::default().has_exclusive());

        assert!(update(3, Some(&"é".repeat(1000)), None).rewards().is_ok());
        assert!(invalid_message(update(3, Some(&"é".repeat(1001)), None).rewards().expect_err("long")).contains("exclusiveText"));
        assert!(update(3, Some("tab\there"), None).rewards().is_err());
        assert!(update(3, Some("bidi\u{202E}x"), None).rewards().is_err());

        let long_url = format!("https://x.example/{}", "a".repeat(300));
        assert!(update(3, None, Some(&long_url)).rewards().is_err());
        assert!(update(3, None, Some(&format!("https://x.example/{}", "a".repeat(282)))).rewards().is_ok());
        for bad in ["http://x.example", "javascript:alert(1)", "https://", "https://x.example/a b"] {
            let err = update(3, None, Some(bad)).rewards().expect_err(bad);
            assert!(invalid_message(err).contains("exclusiveUrl"), "{bad}");
        }
    }

    #[test]
    fn signed_message_format() {
        let rewards = Rewards {
            threshold: 5,
            exclusive_text: Some("Gracias!\nLink abajo".into()),
            exclusive_url: Some("https://x.example/vip".into()),
        };
        assert_eq!(
            signed_message("ana", &rewards, 1_765_000_000),
            "CoffeeOnChain rewards update\nhandle:ana\nthreshold:5\nurl:https://x.example/vip\nts:1765000000\ntext:Gracias!\nLink abajo"
        );
        assert_eq!(
            signed_message("ana", &Rewards::default(), 7),
            "CoffeeOnChain rewards update\nhandle:ana\nthreshold:3\nurl:\nts:7\ntext:"
        );
    }
}
