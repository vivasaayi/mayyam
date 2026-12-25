//! The gateway replaces X-Mayyam-Identity after validating the live passkey session.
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
pub(super) struct Assertion {
    role: String,
    auth_time: i64,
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

    fn verify(&self, req: &ServiceRequest) -> Option<Assertion> {
        let header = |name: &'static str| {
            let mut values = req.headers().get_all(name);
            let value = values.next()?.to_str().ok()?;
            values.next().is_none().then_some(value)
        };
        if header("host") != Some(self.host.as_str())
            || (req.method() != Method::GET
                && header("origin") != Some(self.policy.origin.as_str()))
        {
            return None;
        }
        let token = header("x-mayyam-identity")?;
        let claims = decode::<Assertion>(token, &self.key, &self.checks)
            .ok()?
            .claims;
        let now = chrono::Utc::now().timestamp();
        claims.valid_at(now).then_some(claims)
    }
}

impl Assertion {
    fn valid_at(&self, now: i64) -> bool {
        self.role == "admin"
            && (now - 120..=now).contains(&self.iat)
            && self.exp > now
            && self.exp <= self.iat + 120
            // PostgreSQL rounds the gateway login timestamp while JWT iat truncates.
            && self.auth_time <= self.iat + 1
            && self.auth_time > now - 8 * 3600
            && ["mfa", "webauthn"]
                .iter()
                .all(|required| self.amr.iter().any(|m| m == required))
    }

    // The signature verifier pins one subject per site. Never map arbitrary
    // subjects or Google email addresses to an application administrator.
    pub(super) fn claims(self, user: crate::models::user::Model) -> Option<super::auth::Claims> {
        if !super::session::operator(&user) {
            return None;
        }
        Some(super::auth::Claims {
            sub: user.id.to_string(),
            username: user.username,
            email: Some(user.email),
            roles: vec!["admin".to_string()],
            iat: self.iat,
            exp: self.exp,
        })
    }
}

pub(super) fn inventory_owner(req: &ServiceRequest) -> Option<Assertion> {
    if req.method() != Method::GET
        || !matches!(
            req.path(),
            "/api/auth/profile"
                | "/api/databases"
                | "/api/cloud/resources"
                | "/api/linux/inventory"
                | "/api/postgres/inventory"
                | "/api/aws/inventory/data-services"
        )
    {
        return None;
    }
    GATEWAY.as_ref()?.verify(req)
}

#[test]
fn only_current_owner_passkey_assertions_are_eligible() {
    let now = 100000;
    let mut a = Assertion {
        role: "admin".into(),
        auth_time: now - 60,
        iat: now,
        exp: now + 45,
        amr: vec!["mfa".into()],
    };
    assert!(!a.valid_at(now));
    a.amr.push("webauthn".into());
    assert!(a.valid_at(now));
    a.auth_time = now + 1;
    assert!(a.valid_at(now));
    a.auth_time = now + 2;
    assert!(!a.valid_at(now));
    a.auth_time = now;
    assert!(!a.valid_at(now + 45));
    a.role = "viewer".into();
    assert!(!a.valid_at(now));
    a.role = "admin".into();
    a.auth_time = now - 28800;
    assert!(!a.valid_at(now));
}
