use pbai_core::{ActionPriority, ActionStatus, FxExposure, StrategyHorizon};
use rust_decimal::Decimal;

/// Formats a `Decimal` as an integer with thousand separators (e.g. `1,250,000`).
pub fn fmt_krw(d: Decimal) -> String {
    let rounded = d.round_dp(0);
    let s = rounded.to_string();
    let (sign, digits) = if let Some(rest) = s.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", s.as_str())
    };
    format!("{sign}{}원", group_thousands(digits))
}

/// Formats a `Decimal` as USD with 2 decimal places (e.g. `$2,450.50`).
pub fn fmt_usd(d: Decimal) -> String {
    let rounded = d.round_dp(2);
    let s = format!("{rounded:.2}");
    let (sign, rest) = if let Some(r) = s.strip_prefix('-') {
        ("-", r)
    } else {
        ("", s.as_str())
    };
    let mut parts = rest.splitn(2, '.');
    let int_part = parts.next().unwrap_or("0");
    let frac_part = parts.next().unwrap_or("00");
    format!("{sign}${}.{}", group_thousands(int_part), frac_part)
}

pub fn fmt_pct(d: Decimal) -> String {
    format!("{:.2}%", d.round_dp(2))
}

/// Text shown in place of a figure that was not fetched. Never render it as 0.
pub const UNKNOWN: &str = "확인 불가";

pub fn fmt_opt_krw(d: Option<Decimal>) -> String {
    d.map(fmt_krw).unwrap_or_else(|| UNKNOWN.to_string())
}

pub fn fmt_opt_pct(d: Option<Decimal>) -> String {
    d.map(fmt_pct).unwrap_or_else(|| UNKNOWN.to_string())
}

pub fn fmt_signed_pct(d: Decimal) -> String {
    let r = d.round_dp(2);
    if r > Decimal::ZERO {
        format!("+{r:.2}%")
    } else {
        format!("{r:.2}%")
    }
}

pub fn fx_short_label(fx: FxExposure) -> &'static str {
    match fx {
        FxExposure::KrwPure => "원화순수",
        FxExposure::KrwHedgedGlobal => "환헤지(H)",
        FxExposure::KrwUnhedgedGlobal => "환노출(UH)",
        FxExposure::UsdDirect => "달러직접",
    }
}

pub fn horizon_tab_label(h: StrategyHorizon) -> &'static str {
    match h {
        StrategyHorizon::Daily => "일간 (Daily)",
        StrategyHorizon::Weekly => "주간 (Weekly)",
        StrategyHorizon::Monthly => "월간 (Monthly)",
        StrategyHorizon::Quarterly => "분기 (Quarterly)",
    }
}

pub fn action_status_label(st: ActionStatus) -> &'static str {
    match st {
        ActionStatus::Pending => "대기",
        ActionStatus::Completed => "실행완료",
        ActionStatus::Skipped => "건너뜀",
    }
}

pub fn priority_label(p: ActionPriority) -> &'static str {
    match p {
        ActionPriority::High => "높음",
        ActionPriority::Medium => "보통",
        ActionPriority::Low => "낮음",
    }
}

fn group_thousands(digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
