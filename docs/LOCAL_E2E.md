# Isolated end-to-end smoke test

From a worktree, run:

```sh
bash scripts/e2e.sh up
cd frontend && npm ci --legacy-peer-deps && npx playwright install chromium && cd ..
bash scripts/e2e.sh test
bash scripts/e2e.sh down
```

The first build compiles the Rust and AWS SDK dependencies and can require substantial time, disk, and memory. It uses one Cargo job, an unoptimized release profile, and the LLVM linker. Docker, Compose (with `!reset` and `!override` support), Node.js, and npm are required. The smoke tests register unique users, exercise browser login, and create a saved connection to a separate PostgreSQL fixture. They collect table and column metadata, verify the saved snapshot through the API and UI after reload, and check another user cannot access it.

Each worktree gets a Compose project named from its absolute path. The application and inventory PostgreSQL instances, MySQL, Kafka, ZooKeeper, and LocalStack have no host-published ports. Docker assigns loopback-only frontend and backend ports. The test uses the exact frontend port for that project and never starts or reuses a server on a fixed port. `down` stops and removes this project's containers and network, but retains its named volumes for subsequent runs. The idempotent inventory migration is applied to existing isolated application volumes at startup.

PostgreSQL inventory currently captures visible base tables and their columns; it does not collect views, keys, indexes, row counts, or MySQL inventory. Each successful collection replaces the previous snapshot for that connection. A failed collection leaves the last successful snapshot intact. Other deployments must apply `backend/migrations/022_database_inventory_snapshots.sql` before using this workflow.

For a locally installed compatible Chromium, set `MAYYAM_E2E_CHROMIUM` to its executable path before `test`. Otherwise Playwright uses its installed Chromium. The isolated stack and its credentials are for local testing only.
