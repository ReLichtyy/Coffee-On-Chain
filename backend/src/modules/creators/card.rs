//! Dynamic SVG creator card for Markdown / GitHub README embeds
//! (`GET /api/creators/{handle}/card.svg`).
//!
//! Pure self-contained vector SVG (no scripts, no external assets or images,
//! no `<foreignObject>`) so it renders reliably behind GitHub's Camo image
//! proxy. Visual customization (`accent`, `banner`, `wall`, `lang`) mirrors
//! `frontend/src/lib/tipLook.ts` and stays stateless in query parameters;
//! creator totals, profile, active goal and recent wall tips come live from
//! SQLite.

use std::fmt::Write as _;

use super::model::CreatorView;
use crate::modules::goals::model::GoalView;
use crate::modules::tips::model::TipView;

/// 1 USDC in Stellar's 7-decimal stroop units.
const USDC_UNIT: i128 = 10_000_000;
const CARD_WIDTH: u32 = 480;
const MAX_WALL_TIPS: usize = 2;

/// Accent palette matching `TIP_ACCENTS` in `frontend/src/lib/tipLook.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    #[default]
    Leaf,
    Ink,
    Roast,
    Caramel,
}

impl Accent {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("ink") => Self::Ink,
            Some("roast") => Self::Roast,
            Some("caramel") => Self::Caramel,
            _ => Self::Leaf,
        }
    }

    fn colors(self) -> AccentColors {
        match self {
            Self::Leaf => AccentColors {
                bg: "#1f7a55",
                ink: "#fffdf8",
                on_paper: "#1f7a55",
            },
            Self::Ink => AccentColors {
                bg: "#15171a",
                ink: "#fffdf8",
                on_paper: "#15171a",
            },
            Self::Roast => AccentColors {
                bg: "#8a5636",
                ink: "#fffdf8",
                on_paper: "#8a5636",
            },
            // Caramel is light: dark text on button, darker roast text on warm paper for contrast.
            Self::Caramel => AccentColors {
                bg: "#d49a68",
                ink: "#15171a",
                on_paper: "#8a5636",
            },
        }
    }
}

struct AccentColors {
    bg: &'static str,
    ink: &'static str,
    /// Accessible color when rendered directly on the warm paper card surface.
    on_paper: &'static str,
}

/// Banner mood matching `TIP_BANNERS` in `frontend/src/lib/tipLook.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Banner {
    #[default]
    Farm,
    Afternoon,
    Mist,
}

impl Banner {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("afternoon") => Self::Afternoon,
            Some("mist") => Self::Mist,
            _ => Self::Farm,
        }
    }

    fn colors(self) -> BannerColors {
        match self {
            Self::Farm => BannerColors {
                sky_top: "#f3e4cf",
                sky_bot: "#eae2d2",
                sun: "#d49a68",
                hill_far: "#b9c4b0",
                hill_mid: "#5f8a6f",
                hill_near: "#1b513d",
            },
            Self::Afternoon => BannerColors {
                sky_top: "#f4dec3",
                sky_bot: "#e8cfb3",
                sun: "#cc7f47",
                hill_far: "#c4ad91",
                hill_mid: "#8f6f50",
                hill_near: "#593e29",
            },
            Self::Mist => BannerColors {
                sky_top: "#efede8",
                sky_bot: "#e1e5e3",
                sun: "#c7c1b8",
                hill_far: "#c0c8c3",
                hill_mid: "#8e9d96",
                hill_near: "#586b63",
            },
        }
    }
}

struct BannerColors {
    sky_top: &'static str,
    sky_bot: &'static str,
    sun: &'static str,
    hill_far: &'static str,
    hill_mid: &'static str,
    hill_near: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Es,
    En,
}

impl Lang {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("en") | Some("EN") => Self::En,
            _ => Self::Es,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardOptions {
    pub accent: Accent,
    pub banner: Banner,
    pub show_wall: bool,
    pub lang: Lang,
}

impl CardOptions {
    pub fn from_params(accent: Option<&str>, banner: Option<&str>, wall: Option<&str>, lang: Option<&str>) -> Self {
        let show_wall = matches!(wall.map(str::trim), Some("1" | "true" | "yes"));
        Self {
            accent: Accent::parse(accent),
            banner: Banner::parse(banner),
            show_wall,
            lang: Lang::parse(lang),
        }
    }
}

struct Labels {
    coffees: &'static str,
    tips: &'static str,
    received: &'static str,
    price_prefix: &'static str,
    goal_prefix: &'static str,
    no_message: &'static str,
    cta_prefix: &'static str,
    footer: &'static str,
}

fn labels(lang: Lang) -> Labels {
    match lang {
        Lang::Es => Labels {
            coffees: "Cafecitos",
            tips: "Propinas",
            received: "Recibido",
            price_prefix: "1 cafecito =",
            goal_prefix: "Meta:",
            no_message: "Sin mensaje",
            cta_prefix: "Invitar un cafecito",
            footer: "USDC directo en Stellar · Recibo verificable on-chain",
        },
        Lang::En => Labels {
            coffees: "Coffees",
            tips: "Tips",
            received: "Received",
            price_prefix: "1 coffee =",
            goal_prefix: "Goal:",
            no_message: "No message",
            cta_prefix: "Drop a coffee",
            footer: "Direct USDC on Stellar · Verifiable on-chain receipt",
        },
    }
}

/// Renders the creator's live card as a self-contained SVG document.
pub fn render(creator: &CreatorView, goal: Option<&GoalView>, tips: &[TipView], options: CardOptions) -> String {
    let accent = options.accent.colors();
    let banner = options.banner.colors();
    let text = labels(options.lang);

    let price_str = format_usdc(&creator.price);
    let total_str = format_usdc(&creator.total);

    let has_display_name = creator
        .display_name
        .as_deref()
        .is_some_and(|n| !n.trim().is_empty());
    let title_raw = if has_display_name {
        creator.display_name.as_deref().unwrap_or(&creator.handle)
    } else {
        creator.handle.as_str()
    };
    let title = if has_display_name {
        truncate_chars(title_raw.trim(), 28)
    } else {
        format!("@{}", truncate_chars(&creator.handle, 26))
    };
    let subtitle = if has_display_name {
        format!("@{} · {} {} USDC", creator.handle, text.price_prefix, price_str)
    } else {
        format!("{} {} USDC · Stellar", text.price_prefix, price_str)
    };
    let initial = title_raw
        .trim()
        .trim_start_matches('@')
        .chars()
        .next()
        .or_else(|| creator.handle.chars().next())
        .unwrap_or('C')
        .to_uppercase()
        .to_string();

    let bio = creator
        .bio
        .as_deref()
        .map(collapse_whitespace)
        .filter(|b| !b.is_empty())
        .map(|b| truncate_chars(&b, 64));

    let shown_goal = goal.filter(|g| matches!(g.status, "active" | "completed" | "released"));
    let shown_tips: &[TipView] = if options.show_wall {
        &tips[..tips.len().min(MAX_WALL_TIPS)]
    } else {
        &[]
    };

    // Vertical layout cursor: adapts cleanly to optional bio, goal and wall sections.
    let mut y: u32 = if bio.is_some() { 166 } else { 144 };
    let stats_y = y;
    y += 68;
    let goal_y = shown_goal.map(|_| {
        let top = y;
        y += 64;
        top
    });
    let wall_y = (!shown_tips.is_empty()).then(|| {
        let top = y;
        y += (shown_tips.len() as u32) * 36 + 8;
        top
    });
    let cta_y = y;
    y += 54;
    let footer_y = y + 4;
    let height = y + 18;

    let aria_label = format!(
        "CoffeeOnChain: {} ({} {}, {} USDC)",
        title, creator.coffees, text.coffees, total_str
    );

    let mut out = String::with_capacity(4096);
    let _ = write!(
        out,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{CARD_WIDTH}" height="{height}" viewBox="0 0 {CARD_WIDTH} {height}" role="img" aria-label="{aria}">
<defs>
  <clipPath id="card-clip"><rect x="0.5" y="0.5" width="{inner_w}" height="{inner_h}" rx="20"/></clipPath>
  <clipPath id="banner-clip"><rect x="0.5" y="0.5" width="{inner_w}" height="86"/></clipPath>
  <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0%" stop-color="{sky_top}"/>
    <stop offset="100%" stop-color="{sky_bot}"/>
  </linearGradient>
  <clipPath id="bean-s"><path d="M24.5 0C19 12 30 20 24 24.5C18 29 29 36 23.5 48H48V0Z"/></clipPath>
</defs>
<style>
  text {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }}
</style>
<g clip-path="url(#card-clip)">
  <rect x="0.5" y="0.5" width="{inner_w}" height="{inner_h}" rx="20" fill="#fffdf8"/>
  <g clip-path="url(#banner-clip)">
    <rect x="0" y="0" width="{CARD_WIDTH}" height="88" fill="url(#sky)"/>
    <circle cx="378" cy="36" r="32" fill="{sun}" fill-opacity="0.24"/>
    <circle cx="378" cy="36" r="15" fill="{sun}" fill-opacity="0.85"/>
    <path d="M0 58 C60 49 115 44 170 48 C225 52 255 30 305 24 C340 20 370 36 410 44 C440 50 462 46 480 49 V88 H0 Z" fill="{hill_far}" fill-opacity="0.72"/>
    <path d="M0 68 C70 60 130 66 200 58 C265 50 320 44 390 52 C432 57 458 53 480 56 V88 H0 Z" fill="{hill_mid}"/>
    <path d="M0 76 C85 68 155 77 240 72 C320 67 390 60 480 70 V88 H0 Z" fill="{hill_near}"/>
  </g>
  <g transform="translate(300, 14)">
    <rect x="0" y="0" width="162" height="28" rx="14" fill="#fffdf8" fill-opacity="0.93" stroke="#e6dfd3"/>
    <g transform="translate(9, 4) scale(0.42)">
      <g transform="rotate(-34 24 24)">
        <path d="M24.6 3.6C34.8 3.8 40.8 13 40.6 24.6C40.4 36.4 33 44.6 23 44.2C13.2 43.8 7.4 35 7.6 23.8C7.8 12.4 14.6 3.4 24.6 3.6Z" fill="#8a5636"/>
        <path d="M24.6 3.6C34.8 3.8 40.8 13 40.6 24.6C40.4 36.4 33 44.6 23 44.2C13.2 43.8 7.4 35 7.6 23.8C7.8 12.4 14.6 3.4 24.6 3.6Z" fill="#5e3720" clip-path="url(#bean-s)"/>
        <rect x="21" y="7.4" width="7.6" height="18.8" rx="3.8" transform="rotate(5 24.8 16.8)" fill="none" stroke="#fffdf8" stroke-width="2.4"/>
        <rect x="19.6" y="21.8" width="7.6" height="18.8" rx="3.8" transform="rotate(5 23.4 31.2)" fill="none" stroke="#fffdf8" stroke-width="2.4"/>
      </g>
    </g>
    <text x="33" y="18" font-size="11" font-weight="700" fill="#15171a">CoffeeOnChain</text>
    <text x="118" y="18" font-size="10.5" font-weight="500" fill="#66625c">· Stellar</text>
  </g>
  <circle cx="48" cy="86" r="28" fill="{accent_bg}" stroke="#fffdf8" stroke-width="4"/>
  <text x="48" y="95" text-anchor="middle" font-size="24" font-weight="700" fill="{accent_ink}">{initial}</text>
  <text x="88" y="110" font-size="18" font-weight="700" fill="#15171a">{title}</text>
  <text x="88" y="128" font-size="12" fill="#66625c">{subtitle}</text>
"##,
        inner_w = CARD_WIDTH - 1,
        inner_h = height - 1,
        aria = xml_escape(&aria_label),
        sky_top = banner.sky_top,
        sky_bot = banner.sky_bot,
        sun = banner.sun,
        hill_far = banner.hill_far,
        hill_mid = banner.hill_mid,
        hill_near = banner.hill_near,
        accent_bg = accent.bg,
        accent_ink = accent.ink,
        initial = xml_escape(&initial),
        title = xml_escape(&title),
        subtitle = xml_escape(&subtitle),
    );

    if let Some(bio_text) = bio {
        let _ = writeln!(
            out,
            r##"  <text x="20" y="152" font-size="12.5" fill="#4f4b46">{}</text>"##,
            xml_escape(&bio_text)
        );
    }

    // Three live on-chain stats.
    let _ = write!(
        out,
        r##"  <rect x="20" y="{stats_y}" width="140" height="56" rx="12" fill="#f6f1e7" stroke="#e6dfd3"/>
  <text x="32" y="{s_lbl}" font-size="11" fill="#66625c">{lbl_coffees}</text>
  <text x="32" y="{s_val}" font-size="19" font-weight="700" fill="#15171a">{coffees}</text>
  <rect x="170" y="{stats_y}" width="140" height="56" rx="12" fill="#f6f1e7" stroke="#e6dfd3"/>
  <text x="182" y="{s_lbl}" font-size="11" fill="#66625c">{lbl_tips}</text>
  <text x="182" y="{s_val}" font-size="19" font-weight="700" fill="#15171a">{tips}</text>
  <rect x="320" y="{stats_y}" width="140" height="56" rx="12" fill="#f6f1e7" stroke="#e6dfd3"/>
  <text x="332" y="{s_lbl}" font-size="11" fill="#66625c">{lbl_received}</text>
  <text x="332" y="{s_val}" font-size="17" font-weight="700" fill="{accent_paper}">{total} USDC</text>
"##,
        s_lbl = stats_y + 20,
        s_val = stats_y + 43,
        lbl_coffees = text.coffees,
        lbl_tips = text.tips,
        lbl_received = text.received,
        coffees = creator.coffees,
        tips = creator.tips,
        accent_paper = accent.on_paper,
        total = xml_escape(&total_str),
    );

    if let (Some(g), Some(gy)) = (shown_goal, goal_y) {
        let g_title = truncate_chars(&collapse_whitespace(&g.title), 32);
        let raised_num = parse_i128(&g.raised).max(0);
        let target_num = parse_i128(&g.target).max(1);
        let fill_w = if raised_num == 0 {
            0
        } else {
            let scaled = (raised_num.min(target_num) * 416) / target_num;
            (scaled as u32).clamp(8, 416)
        };
        let progress_text = format!("{} / {} USDC", format_usdc(&g.raised), format_usdc(&g.target));
        let _ = write!(
            out,
            r##"  <rect x="20" y="{gy}" width="440" height="52" rx="12" fill="#f6f1e7" stroke="#e6dfd3"/>
  <text x="32" y="{g_txt}" font-size="12" font-weight="600" fill="#15171a">{prefix} {g_title}</text>
  <text x="448" y="{g_txt}" text-anchor="end" font-size="11.5" font-weight="600" fill="#66625c">{progress}</text>
  <rect x="32" y="{g_bar}" width="416" height="8" rx="4" fill="#e6dfd3"/>
"##,
            g_txt = gy + 21,
            g_bar = gy + 33,
            prefix = text.goal_prefix,
            g_title = xml_escape(&g_title),
            progress = xml_escape(&progress_text),
        );
        if fill_w > 0 {
            let _ = writeln!(
                out,
                r##"  <rect x="32" y="{}" width="{fill_w}" height="8" rx="4" fill="{}"/>"##,
                gy + 33,
                accent.bg
            );
        }
    }

    if let Some(wy) = wall_y {
        for (i, tip) in shown_tips.iter().enumerate() {
            let row_y = wy + (i as u32) * 36;
            let cleaned = collapse_whitespace(&tip.message);
            let (msg_text, msg_color) = if cleaned.is_empty() {
                (text.no_message.to_string(), "#8a847c")
            } else {
                (truncate_chars(&cleaned, 42), "#3a3632")
            };
            let amt = format!("+{} USDC", format_usdc(&tip.amount));
            let _ = write!(
                out,
                r##"  <rect x="20" y="{row_y}" width="440" height="30" rx="9" fill="#faf6ee" stroke="#ece5d9"/>
  <text x="32" y="{ry_txt}" font-size="11.5" font-weight="700" fill="{accent_paper}">{coffees}x</text>
  <text x="60" y="{ry_txt}" font-size="11.5" fill="{msg_color}">{msg}</text>
  <text x="448" y="{ry_txt}" text-anchor="end" font-size="11.5" font-weight="600" fill="#15171a">{amt}</text>
"##,
                ry_txt = row_y + 19,
                accent_paper = accent.on_paper,
                coffees = tip.coffees,
                msg = xml_escape(&msg_text),
                amt = xml_escape(&amt),
            );
        }
    }

    let cta_text = format!("{} · {} USDC  ↗", text.cta_prefix, price_str);
    let _ = write!(
        out,
        r##"  <rect x="20" y="{cta_y}" width="440" height="40" rx="12" fill="{accent_bg}"/>
  <text x="240" y="{cta_txt_y}" text-anchor="middle" font-size="13.5" font-weight="600" fill="{accent_ink}">{cta_text}</text>
  <text x="240" y="{footer_y}" text-anchor="middle" font-size="11" fill="#7a746c">{footer}</text>
</g>
<rect x="0.5" y="0.5" width="{inner_w}" height="{inner_h}" rx="20" fill="none" stroke="#e6dfd3"/>
</svg>"##,
        cta_txt_y = cta_y + 25,
        accent_bg = accent.bg,
        accent_ink = accent.ink,
        cta_text = xml_escape(&cta_text),
        footer = text.footer,
        inner_w = CARD_WIDTH - 1,
        inner_h = height - 1,
    );

    out
}

/// Highest coffee count supported by quick-amount buttons (matches `MAX_COFFEES` in `TipBox.tsx`).
pub const MAX_BUTTON_COFFEES: u32 = 5;

/// Renders a compact, tactile quick-amount pill button SVG for a creator
/// (`GET /api/creators/{handle}/button.svg?coffees=3&accent=leaf&lang=es`),
/// showing the exact USDC total for `coffees` at the creator's live price.
pub fn render_button(creator: &CreatorView, coffees: u32, accent: Accent, lang: Lang) -> String {
    let count = coffees.clamp(1, MAX_BUTTON_COFFEES);
    let unit_price = parse_i128(&creator.price).max(0);
    let total_units = unit_price.saturating_mul(i128::from(count));
    let total_str = format_usdc(&total_units.to_string());
    let colors = accent.colors();

    let coffee_label = match (lang, count) {
        (Lang::Es, 1) => "1 cafecito".to_string(),
        (Lang::Es, n) => format!("{n} cafecitos"),
        (Lang::En, 1) => "1 coffee".to_string(),
        (Lang::En, n) => format!("{n} coffees"),
    };
    let text = format!("{coffee_label} · {total_str} USDC");
    // Size the pill cleanly to the label length (7px/char + icon + horizontal padding).
    let width: u32 = ((text.chars().count() as u32) * 7 + 52).max(146);
    let height: u32 = 38;
    let aria = format!("CoffeeOnChain: {text} (@{})", creator.handle);

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="{aria}">
<style>
  text {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }}
</style>
<rect x="0.5" y="0.5" width="{inner_w}" height="{inner_h}" rx="12" fill="{bg}" stroke="{bg}"/>
<g transform="translate(14, 10)" fill="none" stroke="{ink}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
  <path d="M2 5h11v6a4.5 4.5 0 0 1-4.5 4.5h-2A4.5 4.5 0 0 1 2 11V5Z"/>
  <path d="M13 6.5h1.5a2.5 2.5 0 0 1 0 5H13"/>
  <path d="M5 1.5v1.5M8.5 1.5v1.5"/>
</g>
<text x="38" y="23.5" font-size="12.5" font-weight="600" fill="{ink}">{label}</text>
</svg>"##,
        inner_w = width - 1,
        inner_h = height - 1,
        aria = xml_escape(&aria),
        bg = colors.bg,
        ink = colors.ink,
        label = xml_escape(&text),
    )
}

/// Formats 7-decimal USDC stroops for display (`50000000` -> `"5"`,
/// `25000000` -> `"2.50"`, `1250000` -> `"0.125"`).
pub fn format_usdc(raw: &str) -> String {
    let value = parse_i128(raw);
    let sign = if value < 0 { "-" } else { "" };
    let abs = value.unsigned_abs();
    let whole = abs / (USDC_UNIT as u128);
    let frac = abs % (USDC_UNIT as u128);
    if frac == 0 {
        return format!("{sign}{whole}");
    }
    let padded = format!("{frac:07}");
    let trimmed = padded.trim_end_matches('0');
    if trimmed.len() == 1 {
        format!("{sign}{whole}.{trimmed}0")
    } else {
        format!("{sign}{whole}.{trimmed}")
    }
}

fn parse_i128(raw: &str) -> i128 {
    raw.trim().parse::<i128>().unwrap_or(0)
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

/// Escapes XML metacharacters and drops ASCII control characters so untrusted
/// creator profiles or tip messages can never inject SVG markup or break XML.
pub fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_creator() -> CreatorView {
        CreatorView {
            owner: "GDEDDZ3ELGQKIJISSB2GMLTDJIIQFWCZOV6KUMY5ZRJWDBRVEXFQE5RU".into(),
            handle: "cafecito_demo".into(),
            price: "50000000".into(),
            tips: 3,
            coffees: 5,
            total: "150000000".into(),
            display_name: Some("Ana Rojas".into()),
            bio: Some("Ilustradora en Costa Rica, subo procesos cada semana.".into()),
            avatar_url: None,
            supporter_threshold: 3,
            has_exclusive: true,
        }
    }

    fn sample_tip(message: &str) -> TipView {
        TipView {
            id: "1".into(),
            from: "GAAA".into(),
            amount: "50000000".into(),
            coffees: 1,
            message: message.into(),
            at: "2026-12-08T12:00:00Z".into(),
            tx_hash: "ab".repeat(32),
        }
    }

    fn sample_goal(status: &'static str) -> GoalView {
        GoalView {
            id: 1,
            handle: "cafecito_demo".into(),
            creator: "GDED".into(),
            title: "Microfono nuevo".into(),
            description: "Para el podcast".into(),
            target: "500000000".into(),
            raised: "250000000".into(),
            contributors: 2,
            contribution_count: 2,
            deadline: 1_800_000_000,
            status,
            escrow_id: Some("CAAA".into()),
            evidence: None,
            created_at: 1_796_000_000,
            release_tx_hash: None,
            refund_tx_hash: None,
            contributions: vec![],
        }
    }

    #[test]
    fn formats_usdc_amounts_cleanly() {
        assert_eq!(format_usdc("0"), "0");
        assert_eq!(format_usdc("50000000"), "5");
        assert_eq!(format_usdc("25000000"), "2.50");
        assert_eq!(format_usdc("1250000"), "0.125");
        assert_eq!(format_usdc("150000000"), "15");
    }

    #[test]
    fn renders_profile_stats_goal_and_wall_with_selected_palette() {
        let creator = sample_creator();
        let goal = sample_goal("active");
        let tips = vec![sample_tip("Buenisimo el tutorial!"), sample_tip("")];
        let opts = CardOptions::from_params(Some("roast"), Some("afternoon"), Some("1"), Some("es"));
        let svg = render(&creator, Some(&goal), &tips, opts);

        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        assert!(svg.contains("Ana Rojas"));
        assert!(svg.contains("@cafecito_demo · 1 cafecito = 5 USDC"));
        assert!(svg.contains(">5</text>"));
        assert!(svg.contains(">3</text>"));
        assert!(svg.contains("15 USDC"));
        assert!(svg.contains("#8a5636"), "roast accent");
        assert!(svg.contains("#f4dec3"), "afternoon banner");
        assert!(svg.contains("Meta: Microfono nuevo"));
        assert!(svg.contains("25 / 50 USDC"));
        assert!(svg.contains("Buenisimo el tutorial!"));
        assert!(svg.contains("Sin mensaje"));
        assert!(svg.contains("Invitar un cafecito · 5 USDC"));
    }

    #[test]
    fn omits_wall_when_disabled_and_supports_english_and_all_themes() {
        let creator = sample_creator();
        let tips = vec![sample_tip("Hidden when wall=0")];
        for (accent, expected_bg) in [
            ("leaf", "#1f7a55"),
            ("ink", "#15171a"),
            ("roast", "#8a5636"),
            ("caramel", "#d49a68"),
        ] {
            for (banner, expected_sky) in [
                ("farm", "#f3e4cf"),
                ("afternoon", "#f4dec3"),
                ("mist", "#efede8"),
            ] {
                let opts = CardOptions::from_params(Some(accent), Some(banner), Some("0"), Some("en"));
                let svg = render(&creator, None, &tips, opts);
                assert!(svg.contains(expected_bg), "accent {accent}");
                assert!(svg.contains(expected_sky), "banner {banner}");
                assert!(!svg.contains("Hidden when wall=0"));
                assert!(svg.contains("Drop a coffee · 5 USDC"));
                assert!(svg.contains("Coffees"));
            }
        }
    }

    #[test]
    fn escapes_untrusted_text_against_svg_injection_and_handles_multibyte_truncation() {
        let mut creator = sample_creator();
        creator.display_name = Some("<script>alert(\"xss\")</script> & café ☕🔥".into());
        creator.bio = Some("<b>hola</b> 'mundo' ".repeat(10));
        let tips = vec![sample_tip(&"<img src=x onerror=alert(1)> ☕".repeat(4))];
        let opts = CardOptions::from_params(None, None, Some("1"), None);
        let svg = render(&creator, None, &tips, opts);

        assert!(!svg.contains("<script>"));
        assert!(!svg.contains("<img "));
        assert!(!svg.contains("<b>"));
        assert!(svg.contains("&lt;script&gt;"));
        assert!(svg.contains("&lt;img src=x"));
    }

    #[test]
    fn unknown_query_values_fall_back_to_defaults_safely() {
        let opts = CardOptions::from_params(Some("neon"), Some("volcano"), Some("nope"), Some("fr"));
        assert_eq!(opts, CardOptions::default());
    }

    #[test]
    fn renders_quick_amount_buttons_with_clamped_count_and_live_total() {
        let creator = sample_creator(); // price = 5 USDC
        let b1 = render_button(&creator, 1, Accent::Leaf, Lang::Es);
        assert!(b1.starts_with("<svg ") && b1.ends_with("</svg>"));
        assert!(b1.contains("1 cafecito · 5 USDC"));
        assert!(b1.contains("#1f7a55"));

        let b3 = render_button(&creator, 3, Accent::Caramel, Lang::En);
        assert!(b3.contains("3 coffees · 15 USDC"));
        assert!(b3.contains("#d49a68"));
        assert!(b3.contains("#15171a"), "dark text on caramel");

        // Clamped to 1..=5.
        assert!(render_button(&creator, 0, Accent::Ink, Lang::Es).contains("1 cafecito · 5 USDC"));
        assert!(render_button(&creator, 99, Accent::Ink, Lang::Es).contains("5 cafecitos · 25 USDC"));
    }
}
