# NaduMayyam release and security record

Reviewed 2026-12-14 against the local draft in `~/work/.org/security.md`, the
environment contract and `~/work/infra/docs/{vps-security,vps-postgres,adding-a-site}.md`.
Product owner and incident contact need confirmation. No exceptions approved.

## Manual pipeline

GitHub Actions remain manual. Use an approved isolated builder with Git, Python 3,
Docker Compose, htpasswd, Node/npm, cargo-audit and the shared .org checkout.
Never run untrusted changes under an operator account. npm runs locally and the
build user can control Docker. Keep production state off the builder.

```sh
bash scripts/env worktree plan
bash scripts/env worktree up
bash scripts/test unit
bash scripts/test integration
bash scripts/test ui
bash scripts/test recovery
bash scripts/tests/secure-cookie.sh
bash scripts/test security
bash scripts/env worktree stop
```

The launcher assigns a loopback port per path. It reports the private state
directory. Use admin and the password in its admin-password file. The app
starts with PostgreSQL 18, embedded migrations and no migration 013 sample AWS rows. Login,
private APIs and browser tests use this disposable database. The broader
Kafka, MySQL, LocalStack and second PostgreSQL fixtures remain in the separate
isolated stack documented in [LOCAL_E2E](../docs/LOCAL_E2E.md). Never point
fixture tests at stable environments. Use `bash scripts/env worktree destroy`
only to remove the current disposable stack and database. Compiler and Cargo
caches and the private state remain for reuse. First builds require considerable
space. MAYYAM_RUST_BUILDER can select an approved preloaded Rust tools image.

The recovery check streams a custom-format dump to a network-disabled
PostgreSQL instance on tmpfs. It verifies migration history, bootstrap state and
the administrator record, then removes the scratch server. For an application
rollback drill, retain a trusted compatible image ID before rebuilding and run
`bash scripts/tests/rollback.sh "$PREVIOUS_IMAGE_ID"` after the rebuild. This
interrupts only the worktree app. Run it outside browser tests. It checks both
images against the same database. Recheck the assigned port afterwards.
Neither drill backs up live data or tests the VPS.

## NaduMayyam private inventory

The reserved domain is `nadumayyam.com`. The proposed private origin is `https://staging.nadumayyam.com`. No domain
registration, DNS update, certificate or public listener is part of this adapter.
The VPS app accepts only a signed gateway identity for the configured owner.
On the VPS, a live WebAuthn session at the gateway replaces the local
password prompt. For each inventory read Mayyam verifies the signed owner
subject, admin role, environment audience, issuer, MFA, WebAuthn and
authentication time. It then checks that its bootstrap owner remains active
with the admin role. No other identity maps to that account. Logout revokes
the gateway session before redirecting to the Google proxy sign-out route.
Worktree and integration deployments retain local password sessions.
Without the gateway, key and policy, private API access fails closed. Mount the
operator-provisioned `identity/` directory read-only as described in
`infra/vps/ansible/apps/mayyam/README.md`. Rotate the pinned public key and
restart the instance to invalidate the prior key and all sessions.

Only GET health is anonymous on the backend. The gateway must also protect
the static UI. The owner can sign in, sign out, read their profile, list their
database inventory and read sanitized cloud inventory for this single-tenant
environment. Provider payloads, arbitrary tags, database passwords and login
names are withheld. Provision only synthetic staging data. All other private
routes, including credential writes and resource operations, are denied.
The same restrictive policy applies to the production manifest. Do not
promote it for full operational use. Local worktree and integration access
continues to support the full test suite.

Run `bash scripts/tests/secure-cookie.sh` on a running disposable worktree.
It creates a temporary RSA key and isolated HTTPS proxy, checks signed claims
and rejection cases, exercises the inventory with synthetic records and checks
logs for disclosure. Never copy the test identity to a stable environment.
Live acceptance still requires real MFA, an approved identity and device,
denial from unauthorized devices, isolated recovery and VPS network checks.

The build uses Vite and Vitest. AWS clients use the modern Smithy HTTPS client
and regional signing. Multi-region SigV4a endpoints are outside this profile.
The Actix listener behind Nginx uses HTTP/1.1. Kubernetes types use the 1.32
API schema. Verify against the target cluster before granting provider access.

## Rust dependency controls

Run `bash scripts/test security` before release. Cargo audit denies all warnings,
including unmaintained and yanked packages. The lockfile pins the maintained
`sad-chrono` implementation for application and transitive use. SQLx, SeaORM,
Arrow and cron require the chrono 0.4 package name. The local compatibility
crate re-exports the same implementation for those callers. It contains no
date arithmetic or copy of upstream Chrono. Verify with
`cargo tree --locked -i sad-chrono` from backend. Keep this adapter until
the dependent libraries support a shared maintained time type directly.

The updated graph replaces dotenv with dotenvy and yaml-rust with yaml-rust2.
Removing unused env_logger drops humantime. Parquet, Smithy, Hyper and SeaORM
dependency updates remove paste, pin-utils and proc-macro-error2. Patched
anyhow, lru, rand, rustix and Tokio versions and replacement spin and
pin-project-lite releases are recorded in Cargo.lock. The binary selects
AWS-LC before constructing TLS clients for Kubernetes and AWS.

## Promotion and recovery

- Mac integration reserves 127.0.0.1 port 20180. The existing mayyam-tailnet
  deployment, port 18765, PostgreSQL 14 data and credentials stay separate.
  No automatic migration or forwarding. Take and restore a backup before any
  cutover. Preserve the existing encryption key for existing encrypted data.
- Fetch origin and fast-forward main. From a clean main revision run
  `bash scripts/build integration --image "mayyam:$(git rev-parse HEAD)"`.
  Review scans, image contents and architecture. A trusted publisher pushes
  to the approved registry and records the digest and revision. Preload it on
  the target. Run `bash scripts/deploy integration --image "$IMAGE_DIGEST_REF"`.
  This requires a repository@sha256 digest, matching revision label and passing
  security checks. Record health, login, restart persistence, backup restore,
  approved-device access and negative access before accepting integration.
- Build linux/amd64 on a native trusted builder from the same revision.
  Validate staging and production manifests with `bash scripts/env staging config`
  and `bash scripts/env production config`. The shared launcher rejects external
  networks. Use the infra Mayyam playbook for VPS deployment. Staging binds
  127.0.0.1 port 20180 on the VPS and production uses 30180. Production requires
  the same digest accepted in staging. Retain the prior artifact and matching
  manifests. Reapply them only after schema compatibility review. An image
  rollback cannot reverse migrations. Restore into a separate database first.

## Security record

| Area | Controls and outstanding evidence |
|---|---|
| Data | Saved resource credentials, cloud inventory, costs, schemas, telemetry and prompts. Operators must define retention, deletion and approved recipients before real data. No providers configured by this adapter. |
| Access | Local web, health and login. Managed registration is disabled at both layers. Only the active bootstrap owner with the admin role can sign in. Each private request reloads the owner and checks their status and role. No public ingress. VPS access is limited to private inventory. Live MFA and recovery still require verification. |
| Sessions | Managed login issues an opaque HttpOnly SameSite Strict cookie. VPS cookies require HTTPS and use the __Host- prefix. Origin must match the host for writes through Nginx. Keep Actix loopback-only. In-memory sessions expire after 10 idle or 30 total minutes and are revoked by logout or process restart. Run one replica. Unmanaged legacy deployments still use local storage and bearer tokens. |
| Identities | Non-root runtime, no capabilities, read-only root and bounded resources. Role mayyam owns its database for migrations. App receives only app files from private state. Operator must manage rotation, preserve encryption material and verify invalidation. |
| Recovery | Mac and VPS data are separate. Backup owner, RPO/RTO, off-host restore, alerts, incident drills and denial of VPS-to-Mac access need evidence. Isolate affected services and revoke sessions and provider credentials before recovery. |
| Local evidence | Two independent stacks, distinct passwords, ports and data, cross-login denial, successful restart and teardown isolation. Anonymous data requests, default password and registration rejected. |
| Release blockers | Gitleaks found no unreviewed matches. Six inline exceptions cover public encryption fixtures in the legacy YAML files. Never reuse these values. Run all three scanners on every candidate. A clean dependency scan cannot establish live identity or network isolation. No live VPS acceptance, registry publication or stable promotion. |

### Native VPS candidate builder

After reviewing the synchronized main revision and running the security checks,
dispatch **Mayyam release candidate** on main. The default run builds and checks
the image without publishing. Publication requires an existing private GHCR package
under vivasaayi with access granted to this workflow. Set the repository
variable `MAYYAM_PRIVATE_REPOSITORY` to its full ghcr.io path. The workflow
rejects the public mayyam package, inaccessible packages and first-time
creation. Enable `publish` only after confirming visibility. Retain the
digest from the run summary. The repository and workflow logs are public.
Never supply VPS credentials to the workflow.

The native amd64 runner compiles only the selected source inputs, runs frontend
tests, packages the common runtime Dockerfile, checks metadata and starts the CLI
and Nginx configuration check under the application UID. The workflow does not
approve integration, perform an application login, or deploy. Use the digest for
integration on a compatible Docker engine and preload that same digest for the
reviewed staging and production playbooks. Keep release records outside Git.
