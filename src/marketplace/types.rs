use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketplaceError {
    Invalid,
    Authentication,
    Denied,
    Conflict,
    Unavailable,
    Capacity,
    Database,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountType {
    User,
    Organization,
}
impl AccountType {
    pub(crate) fn from_api(v: &str) -> Result<Self, MarketplaceError> {
        match v {
            "User" => Ok(Self::User),
            "Organization" => Ok(Self::Organization),
            _ => Err(MarketplaceError::Denied),
        }
    }
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Organization => "Organization",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub id: i64,
    pub price_model: String,
    pub trial: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: i64,
    pub account_type: AccountType,
    pub plan: Option<Plan>,
    pub effective_at: i64,
    pub active: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseAction {
    Purchased,
    Cancelled,
}
#[derive(Clone, Debug)]
pub struct Event {
    pub action: PurchaseAction,
    pub account_id: i64,
    pub account_type: AccountType,
    pub plan: Plan,
    pub effective_at: i64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub duplicate: bool,
    pub state: MarketplaceState,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketplaceState {
    pub account_id: i64,
    pub account_type: AccountType,
    pub plan_id: Option<i64>,
    pub active: bool,
    pub effective_at: i64,
    pub cancellation_blocked: bool,
    pub provisioned: bool,
    pub installation_id: Option<i64>,
}

impl Event {
    pub(crate) fn parse(body: &[u8]) -> Result<Self, MarketplaceError> {
        let v: Value = serde_json::from_slice(body).map_err(|_| MarketplaceError::Invalid)?;
        let action = match v["action"].as_str() {
            Some("purchased") => PurchaseAction::Purchased,
            Some("cancelled") => PurchaseAction::Cancelled,
            _ => return Err(MarketplaceError::Invalid),
        };
        let purchase = &v["marketplace_purchase"];
        let account_id = positive(&purchase["account"]["id"])?;
        let account_type = AccountType::from_api(
            purchase["account"]["type"]
                .as_str()
                .ok_or(MarketplaceError::Invalid)?,
        )?;
        let plan = Plan {
            id: positive(&purchase["plan"]["id"])?,
            price_model: String::new(),
            trial: purchase["on_free_trial"]
                .as_bool()
                .ok_or(MarketplaceError::Invalid)?,
        };
        if plan.trial {
            return Err(MarketplaceError::Denied);
        }
        let effective_at = parse_rfc3339(
            v["effective_date"]
                .as_str()
                .ok_or(MarketplaceError::Invalid)?,
        )?;
        Ok(Self {
            action,
            account_id,
            account_type,
            plan,
            effective_at,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_strict_effective_dates_and_orders_offsets() {
        assert_eq!(
            parse_rfc3339("2026-01-01T00:00:00Z").unwrap(),
            parse_rfc3339("2025-12-31T19:00:00-05:00").unwrap()
        );
        assert!(parse_rfc3339("2026-02-30T00:00:00Z").is_err());
        assert!(parse_rfc3339("2026-01-01T00:00:00").is_err());
    }

    #[test]
    fn accepts_only_free_plan_purchase_or_cancellation_actions() {
        let base = r#"{"action":"purchased","effective_date":"2026-01-01T00:00:00Z","marketplace_purchase":{"account":{"id":12,"type":"Organization"},"plan":{"id":4},"on_free_trial":false}}"#;
        assert_eq!(
            Event::parse(base.as_bytes()).unwrap().action,
            PurchaseAction::Purchased
        );
        let trial = base.replace("\"on_free_trial\":false", "\"on_free_trial\":true");
        assert_eq!(
            Event::parse(trial.as_bytes()).unwrap_err(),
            MarketplaceError::Denied
        );
        let paid = base.replace("\"action\":\"purchased\"", "\"action\":\"changed\"");
        assert_eq!(
            Event::parse(paid.as_bytes()).unwrap_err(),
            MarketplaceError::Invalid
        );
    }
}

fn positive(v: &Value) -> Result<i64, MarketplaceError> {
    v.as_i64()
        .filter(|n| *n > 0)
        .ok_or(MarketplaceError::Invalid)
}

/// Converts strictly shaped RFC3339 timestamps to UTC milliseconds without a dependency.
pub(crate) fn parse_rfc3339(s: &str) -> Result<i64, MarketplaceError> {
    if s.len() < 20 || !s.is_ascii() {
        return Err(MarketplaceError::Invalid);
    }
    let b = s.as_bytes();
    let num = |a: usize, z: usize| -> Result<i64, MarketplaceError> {
        let span = s
            .get(a..z)
            .filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
            .ok_or(MarketplaceError::Invalid)?;
        span.parse().map_err(|_| MarketplaceError::Invalid)
    };
    if b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't')
        || b[13] != b':'
        || b[16] != b':'
    {
        return Err(MarketplaceError::Invalid);
    }
    let (y, m, d, h, mi, se) = (
        num(0, 4)?,
        num(5, 7)?,
        num(8, 10)?,
        num(11, 13)?,
        num(14, 16)?,
        num(17, 19)?,
    );
    if !(1..=12).contains(&m) || h > 23 || mi > 59 || se > 59 {
        return Err(MarketplaceError::Invalid);
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mdays = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > mdays[(m - 1) as usize] {
        return Err(MarketplaceError::Invalid);
    }
    let mut i = 19;
    let mut ms = 0i64;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start || i - start > 9 {
            return Err(MarketplaceError::Invalid);
        }
        let frac = &s[start..i];
        let digits = frac.len().min(3);
        ms = frac[..digits]
            .parse::<i64>()
            .map_err(|_| MarketplaceError::Invalid)?
            * [100, 10, 1][digits - 1];
    }
    let offset = match b.get(i) {
        Some(b'Z') | Some(b'z') if i + 1 == b.len() => 0i64,
        Some(sign @ (b'+' | b'-')) if i + 6 == b.len() && b[i + 3] == b':' => {
            let oh = num(i + 1, i + 3)?;
            let om = num(i + 4, i + 6)?;
            if oh > 23 || om > 59 {
                return Err(MarketplaceError::Invalid);
            };
            let x = oh * 60 + om;
            if *sign == b'+' { x } else { -x }
        }
        _ => return Err(MarketplaceError::Invalid),
    };
    let mut yy = y;
    let mm = m;
    yy -= i64::from(mm <= 2);
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * (mm + if mm > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days.checked_mul(86400000)
        .and_then(|x| x.checked_add((h * 3600 + mi * 60 + se - offset * 60) * 1000 + ms))
        .ok_or(MarketplaceError::Invalid)
}
