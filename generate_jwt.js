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


// JWT Token generation script (dev utility)
const jwt = require('jsonwebtoken');
const fs = require('fs');

// Compute issued-at and expiration
const nowSec = Math.floor(Date.now() / 1000);
const expSec = nowSec + 60 * 60 * 24; // 24 hours

// Payload must match backend Claims struct in backend/src/middleware/auth.rs
// Claims { sub: String, username: String, email: Option<String>, roles: Vec<String>, exp: i64, iat: i64 }
const userPayload = {
  sub: "00000000-0000-0000-0000-000000000001", // admin user UUID from database
  username: "admin",
  email: "admin@mayyam.local",
  roles: ["admin", "user"],
  iat: nowSec,
  exp: expSec,
};

const secretKey = process.env.JWT_SECRET;
if (!secretKey) throw new Error('Set the isolated development JWT_SECRET first');
const token = jwt.sign(userPayload, secretKey, { algorithm: 'HS256' });
fs.writeFileSync('token.txt', token, { mode: 0o600, flag: 'wx' });
console.log('JWT saved to token.txt');
