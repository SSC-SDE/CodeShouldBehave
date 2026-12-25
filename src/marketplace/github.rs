use super::{MarketplaceAuthority, types::*};
use crate::github_app_setup::parse_app_rsa_key;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    rand::SystemRandom,
    signature::{RSA_PKCS1_SHA256, RsaKeyPair},
};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct GitHubMarketplaceConfig {
    pub app_id: i64,
    pub client_id: String,
    pub private_key_pem: Vec<u8>,
    pub client_secret: String,
    pub free_plan_ids: Vec<i64>,
}
pub struct GitHubMarketplace {
    app_id: i64,
    client_id: String,
    secret: String,
    key: RsaKeyPair,
    free_plan_ids: std::collections::HashSet<i64>,
    http: ureq::Agent,
}
impl GitHubMarketplace {
    pub fn new(config: GitHubMarketplaceConfig) -> Result<Self, MarketplaceError> {
        if config.app_id <= 0
            || config.client_id.is_empty()
            || config.client_id.len() > 64
            || !config.client_id.bytes().all(|b| b.is_ascii_alphanumeric())
            || config.client_secret.len() < 16
            || config.client_secret.len() > 256
            || !config
                .client_secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || config.free_plan_ids.is_empty()
            || config.free_plan_ids.len() > 100
            || config.free_plan_ids.iter().any(|id| *id <= 0)
        {
            return Err(MarketplaceError::Invalid);
        }
        let key =
            parse_app_rsa_key(&config.private_key_pem).map_err(|_| MarketplaceError::Invalid)?;
        let http = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(true)
            .max_response_header_size(16384)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Ok(Self {
            app_id: config.app_id,
            client_id: config.client_id,
            secret: config.client_secret,
            key,
            free_plan_ids: config.free_plan_ids.into_iter().collect(),
            http,
        })
    }
    fn jwt(&self) -> Result<String, MarketplaceError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| MarketplaceError::Unavailable)?
            .as_secs() as i64;
        let head = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&json!({"iat":now-60,"exp":now+540,"iss":self.client_id}))
                .map_err(|_| MarketplaceError::Unavailable)?,
        );
        let msg = format!("{head}.{payload}");
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                msg.as_bytes(),
                &mut signature,
            )
            .map_err(|_| MarketplaceError::Unavailable)?;
        Ok(format!("{msg}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }
    fn get(&self, path: &str, token: &str) -> Result<Value, MarketplaceError> {
        if !path.starts_with('/') || path.starts_with("//") || path.contains('#') {
            return Err(MarketplaceError::Invalid);
        }
        let mut auth = ureq::http::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| MarketplaceError::Authentication)?;
        auth.set_sensitive(true);
        let mut res = self
            .http
            .get(format!("https://api.github.com{path}"))
            .header("Authorization", auth)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .header("User-Agent", "CodeShouldBehave-Marketplace")
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(401) => MarketplaceError::Authentication,
                ureq::Error::StatusCode(403 | 429) => MarketplaceError::Capacity,
                ureq::Error::StatusCode(404) => MarketplaceError::Denied,
                _ => MarketplaceError::Unavailable,
            })?;
        let bytes = res
            .body_mut()
            .with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .map_err(|_| MarketplaceError::Unavailable)?;
        serde_json::from_slice(&bytes).map_err(|_| MarketplaceError::Unavailable)
    }
    fn account_from_api(&self, v: &Value) -> Result<Account, MarketplaceError> {
        parse_app_account(v, &self.free_plan_ids)
    }
}

fn parse_app_account(
    v: &Value,
    free_plan_ids: &std::collections::HashSet<i64>,
) -> Result<Account, MarketplaceError> {
    let id = v["id"]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or(MarketplaceError::Unavailable)?;
    let account_type =
        AccountType::from_api(v["type"].as_str().ok_or(MarketplaceError::Unavailable)?)?;
    let p = &v["marketplace_purchase"];
    let planv = &p["plan"];
    let plan = if planv.is_object() {
        let id = planv["id"]
            .as_i64()
            .filter(|n| *n > 0)
            .ok_or(MarketplaceError::Unavailable)?;
        let price_model = planv["price_model"]
            .as_str()
            .ok_or(MarketplaceError::Unavailable)?
            .to_owned();
        if price_model != "FREE"
            || !free_plan_ids.contains(&id)
            || planv["monthly_price_in_cents"].as_i64() != Some(0)
            || planv["yearly_price_in_cents"].as_i64() != Some(0)
        {
            return Err(MarketplaceError::Denied);
        }
        Some(Plan {
            id,
            price_model,
            trial: p["on_free_trial"]
                .as_bool()
                .ok_or(MarketplaceError::Unavailable)?
                || planv["has_free_trial"]
                    .as_bool()
                    .ok_or(MarketplaceError::Unavailable)?,
        })
    } else {
        None
    };
    let effective_at = super::types::parse_rfc3339(
        p["updated_at"]
            .as_str()
            .ok_or(MarketplaceError::Unavailable)?,
    )?;
    let active = p["is_installed"]
        .as_bool()
        .ok_or(MarketplaceError::Unavailable)?;
    Ok(Account {
        id,
        account_type,
        plan,
        effective_at,
        active,
    })
}

fn parse_user_purchase(
    v: &Value,
    free_plan_ids: &std::collections::HashSet<i64>,
) -> Result<Account, MarketplaceError> {
    let account = &v["account"];
    let planv = &v["plan"];
    let id = account["id"]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or(MarketplaceError::Unavailable)?;
    let account_type = AccountType::from_api(
        account["type"]
            .as_str()
            .ok_or(MarketplaceError::Unavailable)?,
    )?;
    let plan_id = planv["id"]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or(MarketplaceError::Unavailable)?;
    let price_model = planv["price_model"]
        .as_str()
        .ok_or(MarketplaceError::Unavailable)?
        .to_owned();
    if price_model != "FREE"
        || !free_plan_ids.contains(&plan_id)
        || planv["monthly_price_in_cents"].as_i64() != Some(0)
        || planv["yearly_price_in_cents"].as_i64() != Some(0)
    {
        return Err(MarketplaceError::Denied);
    }
    let trial = v["on_free_trial"]
        .as_bool()
        .ok_or(MarketplaceError::Unavailable)?
        || planv["has_free_trial"]
            .as_bool()
            .ok_or(MarketplaceError::Unavailable)?;
    if trial {
        return Err(MarketplaceError::Denied);
    }
    let effective_at = match v["updated_at"].as_str() {
        Some(at) => super::types::parse_rfc3339(at)?,
        None if v["updated_at"].is_null() => 0,
        None => return Err(MarketplaceError::Unavailable),
    };
    Ok(Account {
        id,
        account_type,
        plan: Some(Plan {
            id: plan_id,
            price_model,
            trial,
        }),
        effective_at,
        active: false,
    })
}

impl MarketplaceAuthority for GitHubMarketplace {
    fn account(&self, id: i64) -> Result<Account, MarketplaceError> {
        if id <= 0 {
            return Err(MarketplaceError::Invalid);
        };
        let jwt = self.jwt()?;
        let v = self.get(&format!("/marketplace_listing/accounts/{id}"), &jwt)?;
        let a = self.account_from_api(&v)?;
        if a.id != id {
            return Err(MarketplaceError::Denied);
        }
        Ok(a)
    }
    fn installation(&self, id: i64) -> Result<Account, MarketplaceError> {
        if id <= 0 {
            return Err(MarketplaceError::Invalid);
        };
        let jwt = self.jwt()?;
        let v = self.get(&format!("/app/installations/{id}"), &jwt)?;
        if v["id"].as_i64() != Some(id)
            || v["app_id"].as_i64() != Some(self.app_id)
            || v.get("suspended_at") != Some(&Value::Null)
        {
            return Err(MarketplaceError::Denied);
        };
        let a = &v["account"];
        Ok(Account {
            id: a["id"]
                .as_i64()
                .filter(|n| *n > 0)
                .ok_or(MarketplaceError::Unavailable)?,
            account_type: AccountType::from_api(
                a["type"].as_str().ok_or(MarketplaceError::Unavailable)?,
            )?,
            plan: None,
            effective_at: 0,
            active: true,
        })
    }
    fn free_plan(&self, plan_id: i64) -> bool {
        self.free_plan_ids.contains(&plan_id)
    }

    fn revoke_oauth_token(&self, token: &str) -> Result<(), MarketplaceError> {
        if token.len() < 16 || token.len() > 16384 {
            return Err(MarketplaceError::Invalid);
        }
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", self.client_id, self.secret));
        let mut auth = ureq::http::HeaderValue::from_str(&format!("Basic {basic}"))
            .map_err(|_| MarketplaceError::Authentication)?;
        auth.set_sensitive(true);
        let res = self
            .http
            .delete(format!(
                "https://api.github.com/applications/{}/token",
                self.client_id
            ))
            .header("Authorization", auth)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .header("User-Agent", "CodeShouldBehave-Marketplace")
            .header("Content-Type", "application/json")
            .force_send_body()
            .send(
                serde_json::to_vec(&json!({"access_token":token}))
                    .map_err(|_| MarketplaceError::Unavailable)?,
            )
            .map_err(|_| MarketplaceError::Unavailable)?;
        match res.status().as_u16() {
            204 => Ok(()),
            401 => Err(MarketplaceError::Authentication),
            403 | 429 => Err(MarketplaceError::Capacity),
            _ => Err(MarketplaceError::Unavailable),
        }
    }
    fn user_purchases(&self, token: &str) -> Result<Vec<Account>, MarketplaceError> {
        if token.len() < 16 || token.len() > 16384 {
            return Err(MarketplaceError::Invalid);
        }
        let mut result = Vec::new();
        for page in 1..=3 {
            let v = self.get(
                &format!("/user/marketplace_purchases?per_page=100&page={page}"),
                token,
            )?;
            let rows = v.as_array().ok_or(MarketplaceError::Unavailable)?;
            if rows.len() > 100 {
                return Err(MarketplaceError::Capacity);
            }
            for row in rows {
                let id = row["plan"]["id"]
                    .as_i64()
                    .ok_or(MarketplaceError::Unavailable)?;
                if self.free_plan(id) {
                    result.push(parse_user_purchase(row, &self.free_plan_ids)?);
                }
            }
            if rows.len() < 100 {
                return Ok(result);
            }
        }
        return Err(MarketplaceError::Capacity);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_official_flat_user_purchase_without_installation_field() {
        let v = json!({"account":{"id":12,"type":"Organization"},"plan":{"id":7,"price_model":"FREE","monthly_price_in_cents":0,"yearly_price_in_cents":0,"has_free_trial":false},"on_free_trial":false,"updated_at":null});
        let account = parse_user_purchase(&v, &[7].into_iter().collect()).unwrap();
        assert_eq!(account.id, 12);
        assert_eq!(account.account_type, AccountType::Organization);
        assert!(!account.active);
        assert_eq!(account.effective_at, 0);
        assert!(
            account
                .plan
                .is_some_and(|p| p.id == 7 && !p.trial && p.price_model == "FREE")
        );
        assert!(parse_user_purchase(&v, &[8].into_iter().collect()).is_err());
        let paid = json!({"account":{"id":12,"type":"Organization"},"plan":{"id":7,"price_model":"FREE","monthly_price_in_cents":100,"yearly_price_in_cents":100,"has_free_trial":false},"on_free_trial":false,"updated_at":null});
        assert!(parse_user_purchase(&paid, &[7].into_iter().collect()).is_err());
    }
    #[test]
    fn app_account_readback_uses_nested_purchase_updated_at_and_installation_flag() {
        let v = json!({"id":12,"type":"Organization","marketplace_purchase":{"is_installed":true,"on_free_trial":false,"updated_at":"2026-01-03T00:00:00Z","plan":{"id":7,"price_model":"FREE","monthly_price_in_cents":0,"yearly_price_in_cents":0,"has_free_trial":false}}});
        let account = parse_app_account(&v, &[7].into_iter().collect()).unwrap();
        assert_eq!(account.id, 12);
        assert_eq!(account.account_type, AccountType::Organization);
        assert!(account.active);
        assert_eq!(
            account.effective_at,
            super::super::types::parse_rfc3339("2026-01-03T00:00:00Z").unwrap()
        );
        assert_eq!(account.plan.unwrap().id, 7);
    }
}
