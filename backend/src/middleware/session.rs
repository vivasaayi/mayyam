// Copyright (c) 2025 Rajan Panneer Selvam
//
// Licensed under the Business Source License 1.1 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.mariadb.com/bsl11
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use super::auth::Claims;
use crate::models::user::Model;
use actix_web::cookie_0_18::{Cookie, SameSite};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

const IDLE: Duration = Duration::from_secs(600);
const ABSOLUTE: Duration = Duration::from_secs(1800);
struct Session {
    id: Uuid,
    created: Instant,
    last: Instant,
    password: [u8; 32],
}

impl Session {
    fn valid(&self, now: Instant) -> bool {
        now.duration_since(self.created) < ABSOLUTE && now.duration_since(self.last) < IDLE
    }
}

static SESSIONS: LazyLock<Mutex<HashMap<[u8; 32], Session>>> = LazyLock::new(Default::default);

pub fn managed() -> bool {
    std::env::var_os("MAYYAM_DEPLOYMENT").is_some()
}

pub fn secure() -> bool {
    !matches!(
        std::env::var("MAYYAM_DEPLOYMENT").as_deref(),
        Ok("worktree" | "integration")
    )
}

pub fn name() -> &'static str {
    if secure() {
        "__Host-mayyam"
    } else {
        "mayyam_local"
    }
}

pub fn operator(user: &Model) -> bool {
    user.active
        && user.id == Uuid::from_u128(1)
        && user.roles.split(',').any(|s| s.trim() == "admin")
}

fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

pub fn issue(id: Uuid, password: &str) -> Option<Cookie<'static>> {
    let token = Uuid::new_v4().to_string();
    let mut sessions = SESSIONS.lock().ok()?;
    let now = Instant::now();
    sessions.retain(|_, s| s.valid(now));
    if sessions.len() >= 1024 {
        return None;
    }
    sessions.insert(
        digest(&token),
        Session {
            id,
            created: now,
            last: now,
            password: digest(password),
        },
    );
    Some(
        Cookie::build((name(), token))
            .path("/")
            .http_only(true)
            .secure(secure())
            .same_site(SameSite::Strict)
            .build(),
    )
}

pub fn revoke(token: &str) {
    if let Ok(mut sessions) = SESSIONS.lock() {
        sessions.remove(&digest(token));
    }
}

pub fn lookup(token: &str) -> Option<Uuid> {
    let sessions = SESSIONS.lock().ok()?;
    let session = sessions.get(&digest(token))?;
    session.valid(Instant::now()).then_some(session.id)
}

pub fn authorize(token: &str, user: Model) -> Option<Claims> {
    let mut sessions = SESSIONS.lock().ok()?;
    let key = digest(token);
    let s = sessions.get_mut(&key)?;
    let now = Instant::now();
    if !s.valid(now)
        || s.id != user.id
        || !operator(&user)
        || s.password != digest(&user.password_hash)
    {
        sessions.remove(&key);
        return None;
    }
    s.last = now;
    let iat = chrono::Utc::now().timestamp() - now.duration_since(s.created).as_secs() as i64;
    Some(Claims {
        sub: user.id.to_string(),
        username: user.username,
        email: Some(user.email),
        roles: user.roles.split(',').map(|s| s.trim().to_owned()).collect(),
        iat,
        exp: iat + ABSOLUTE.as_secs() as i64,
    })
}

#[test]
fn expires_at_idle_and_absolute_boundaries() {
    let start = Instant::now();
    let mut session = Session {
        id: Uuid::nil(),
        password: [0; 32],
        created: start,
        last: start,
    };
    assert!(session.valid(start));
    assert!(!session.valid(start + IDLE));
    session.last = start + ABSOLUTE - Duration::from_secs(1);
    assert!(!session.valid(start + ABSOLUTE));
}
