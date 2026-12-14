# Mayyam release and security record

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
| Access | Local web, health and login. Managed registration is disabled at both layers. Only the active bootstrap owner with the admin role can sign in. Each private request reloads the owner and checks the password hash and role. No public ingress. Per-resource permissions, step-up authorization, MFA and owner recovery remain outstanding. |
| Sessions | Managed login issues an opaque HttpOnly SameSite Strict cookie. VPS cookies require HTTPS and use the __Host- prefix. Origin must match the host for writes through Nginx. Keep Actix loopback-only. In-memory sessions expire after 10 idle or 30 total minutes and are revoked by logout or process restart. Run one replica. Unmanaged legacy deployments still use local storage and bearer tokens. |
| Identities | Non-root runtime, no capabilities, read-only root and bounded resources. Role mayyam owns its database for migrations. App receives only app files from private state. Operator must manage rotation, preserve encryption material and verify invalidation. |
| Recovery | Mac and VPS data are separate. Backup owner, RPO/RTO, off-host restore, alerts, incident drills and denial of VPS-to-Mac access need evidence. Isolate affected services and revoke sessions and provider credentials before recovery. |
| Local evidence | Two independent stacks, distinct passwords, ports and data, cross-login denial, successful restart and teardown isolation. Anonymous data requests, default password and registration rejected. |
| Release blockers | Gitleaks found no unreviewed matches. Six inline exceptions cover public encryption fixtures in the legacy YAML files. Never reuse these values. npm audit reports 9 high and no critical findings in the build tooling. cargo-audit reports 29 findings including legacy TLS, SQLx and AWS dependencies. The security command must continue to fail until remediation. No live VPS acceptance, registry publication or stable promotion. |
