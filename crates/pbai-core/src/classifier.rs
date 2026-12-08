use crate::domain::{AssetClass, AssetClassificationOverride, Currency, FxExposure, Track};

const KR_ETF_ISSUERS: &[&str] = &[
    "TIGER",
    "KODEX",
    "ACE",
    "SOL",
    "RISE",
    "PLUS",
    "HANARO",
    "KIWOOM",
    "KOSEF",
    "KBSTAR",
    "TIMEFOLIO",
    "WOORI",
    "ARIRANG",
];

const KR_GLOBAL_ETF_KEYWORDS: &[&str] = &[
    "미국",
    "S&P",
    "나스닥",
    "NASDAQ",
    "다우",
    "필라델피아",
    "미국채",
    "미국배당",
    "글로벌",
    "일본",
    "인도",
    "차이나",
    "중국",
    "유럽",
    "선진국",
    "테크TOP10",
    "빅테크",
    "QQQ",
    "SCHD",
    "MSCI",
    "금현물",
    "금선물",
    "은선물",
    "구리선물",
    "원유",
    "원자재",
];

const US_ETF_TICKERS: &[&str] = &[
    "VOO", "SPY", "IVV", "QQQ", "QQQM", "SCHD", "VTI", "VT", "VXUS", "TLT", "SGOV", "BIL",
    "SHY", "IEF", "JEPI", "JEPQ", "SOXX", "SMH", "XLK", "XLV", "XLF", "GLD", "IAU", "SLV",
    "AGQ", "IBIT", "FBTC", "ETHA", "BITO", "BITX", "ETHU", "RGTU", "BMNU", "TQQQ", "SQQQ",
    "SOXL", "SOXS", "TSLL", "NVDL", "MSTY", "CONY", "ULTY",
];

/// Classifies a holding into Track A vs Track B, AssetClass, and effective FxExposure.
/// User overrides always take precedence.
pub fn classify_holding(
    symbol: &str,
    name: &str,
    currency: Currency,
    overrides: &[AssetClassificationOverride],
) -> (Track, AssetClass, FxExposure) {
    let normalized_symbol = symbol.trim();
    if let Some(found) = overrides
        .iter()
        .find(|o| o.symbol.eq_ignore_ascii_case(normalized_symbol))
    {
        return (found.track, found.asset_class, found.fx_exposure);
    }

    let is_kr_market = currency == Currency::Krw || is_krx_numeric_code(normalized_symbol);
    if is_kr_market {
        let upper_name = name.to_uppercase();
        let has_issuer = KR_ETF_ISSUERS.iter().any(|p| upper_name.contains(p));
        let has_global_kw = KR_GLOBAL_ETF_KEYWORDS
            .iter()
            .any(|kw| upper_name.contains(&kw.to_uppercase()));

        if has_issuer && has_global_kw {
            let is_hedged = upper_name.contains("(H)") || name.contains("헤지");
            let fx = if is_hedged {
                FxExposure::KrwHedgedGlobal
            } else {
                FxExposure::KrwUnhedgedGlobal
            };
            return (Track::KrwTrack, AssetClass::KrListedGlobalEtf, fx);
        }

        return (Track::KrwTrack, AssetClass::KrEquity, FxExposure::KrwPure);
    }

    let upper_symbol = normalized_symbol.to_uppercase();
    let upper_name = name.to_uppercase();
    let is_us_etf = US_ETF_TICKERS.contains(&upper_symbol.as_str())
        || upper_name.contains("ETF")
        || upper_name.contains("TRUST")
        || upper_name.contains("INDEX")
        || upper_name.contains("FUND");

    if is_us_etf {
        (
            Track::UsdDirectTrack,
            AssetClass::UsEtf,
            FxExposure::UsdDirect,
        )
    } else {
        (
            Track::UsdDirectTrack,
            AssetClass::UsEquity,
            FxExposure::UsdDirect,
        )
    }
}

fn is_krx_numeric_code(symbol: &str) -> bool {
    symbol.len() == 6 && symbol.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_kr_equity_and_global_etf() {
        assert_eq!(
            classify_holding("005930", "삼성전자", Currency::Krw, &[]),
            (Track::KrwTrack, AssetClass::KrEquity, FxExposure::KrwPure)
        );
        assert_eq!(
            classify_holding("360750", "TIGER 미국S&P500", Currency::Krw, &[]),
            (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwUnhedgedGlobal
            )
        );
        assert_eq!(
            classify_holding("379810", "KODEX 미국나스닥100(H)", Currency::Krw, &[]),
            (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwHedgedGlobal
            )
        );
        assert_eq!(
            classify_holding("144600", "KODEX 은선물(H)", Currency::Krw, &[]),
            (
                Track::KrwTrack,
                AssetClass::KrListedGlobalEtf,
                FxExposure::KrwHedgedGlobal
            )
        );
    }

    #[test]
    fn classifies_us_equity_and_etf() {
        assert_eq!(
            classify_holding("NVDA", "NVIDIA Corp", Currency::Usd, &[]),
            (
                Track::UsdDirectTrack,
                AssetClass::UsEquity,
                FxExposure::UsdDirect
            )
        );
        assert_eq!(
            classify_holding("VOO", "Vanguard S&P 500", Currency::Usd, &[]),
            (
                Track::UsdDirectTrack,
                AssetClass::UsEtf,
                FxExposure::UsdDirect
            )
        );
        assert_eq!(
            classify_holding("AGQ", "AGQ", Currency::Usd, &[]),
            (
                Track::UsdDirectTrack,
                AssetClass::UsEtf,
                FxExposure::UsdDirect
            )
        );
        assert_eq!(
            classify_holding("BITX", "BITX", Currency::Usd, &[]),
            (
                Track::UsdDirectTrack,
                AssetClass::UsEtf,
                FxExposure::UsdDirect
            )
        );
    }

    #[test]
    fn override_takes_precedence() {
        let overrides = vec![AssetClassificationOverride {
            symbol: "069500".to_string(),
            track: Track::KrwTrack,
            asset_class: AssetClass::KrEquity,
            fx_exposure: FxExposure::KrwPure,
            note: Some("KOSPI200 ETF".to_string()),
        }];
        assert_eq!(
            classify_holding("069500", "KODEX 200", Currency::Krw, &overrides),
            (Track::KrwTrack, AssetClass::KrEquity, FxExposure::KrwPure)
        );
    }
}
