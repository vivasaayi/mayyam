//! Private ingress must replace X-Mayyam-Identity on every request. A password or
//! application session alone never authorizes a VPS request.
use actix_web::{dev::ServiceRequest, http::Method};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use std::{fs, sync::LazyLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    origin: String,
    issuer: String,
    subject: String,
}

#[derive(Deserialize)]
struct Assertion {
    iat: i64,
    exp: i64,
    amr: Vec<String>,
}

struct Gateway {
    host: String,
    policy: Policy,
    key: DecodingKey,
    checks: Validation,
}

static GATEWAY: LazyLock<Option<Gateway>> = LazyLock::new(Gateway::load);

impl Gateway {
    fn load() -> Option<Self> {
        let profile = std::env::var("MAYYAM_DEPLOYMENT").ok()?;
        if !matches!(profile.as_str(), "staging" | "production") {
            return None;
        }
        let policy: Policy =
            serde_json::from_slice(&fs::read("/run/identity/policy.json").ok()?).ok()?;
        let host = policy.origin.strip_prefix("https://")?.to_owned();
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
            || policy.subject.trim().is_empty()
            || !policy.issuer.starts_with("https://")
        {
            return None;
        }
        let key = DecodingKey::from_rsa_pem(&fs::read("/run/identity/issuer.pem").ok()?).ok()?;
        let mut checks = Validation::new(Algorithm::RS256);
        checks.leeway = 0;
        checks.validate_nbf = true;
        checks.set_required_spec_claims(&["sub", "aud", "exp", "iss"]);
        checks.set_issuer(&[&policy.issuer]);
        checks.set_audience(&[format!("mayyam-{profile}")]);
        checks.sub = Some(policy.subject.clone());
        Some(Self {
            host,
            policy,
            key,
            checks,
        })
    }

    fn accepts(&self, req: &ServiceRequest) -> bool {
        let header = |name: &'static str| {
            let mut values = req.headers().get_all(name);
            let value = values.next()?.to_str().ok()?;
            values.next().is_none().then_some(value)
        };
        if header("host") != Some(self.host.as_str())
            || (req.method() != Method::GET
                && header("origin") != Some(self.policy.origin.as_str()))
        {
            return false;
        }
        let Some(token) = header("x-mayyam-identity") else {
            return false;
        };
        let Ok(data) = decode::<Assertion>(token, &self.key, &self.checks) else {
            return false;
        };
        let claims = data.claims;
        let now = chrono::Utc::now().timestamp();
        claims.iat <= now
            && claims.iat >= now - 120
            && claims.exp > now
            && claims.exp <= claims.iat + 120
            && claims.amr.iter().any(|method| method == "mfa")
    }
}

pub(super) fn allowed(req: &ServiceRequest) -> bool {
    if req.method() == Method::GET && req.path() == "/health" {
        return true;
    }
    // Initial private staging is an inventory preview. Keep credential writes,
    // resource operations, arbitrary queries and automation unavailable.
    let permitted = matches!(
        (req.method().as_str(), req.path()),
        ("POST", "/api/auth/login" | "/api/auth/logout")
            | (
                "GET",
                "/api/auth/profile" | "/api/databases" | "/api/cloud/resources"
            )
    );
    permitted && GATEWAY.as_ref().is_some_and(|gateway| gateway.accepts(req))
}
