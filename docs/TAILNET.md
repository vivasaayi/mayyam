# Mayyam on the Mac's Tailscale network

This local test deployment runs under the separate Docker Compose project `mayyam-tailnet`. It binds only to the Mac's current Tailscale IPv4 address on TCP port `18765`; PostgreSQL and the backend are private to its Docker network. Its database volume is separate from the end-to-end test stack.

Prerequisites: Docker Desktop and Tailscale running on the Mac, an available port `18765` on its Tailscale address, and frontend dependencies installed. For the first start, run the isolated build (`bash scripts/e2e.sh up`). The deployment copies its compiled backend binary; it does not mount the test stack's database or target volume into the deployment. Later starts can use the cached binary even when the test stack is stopped. Disk and memory requirements for the first build are described in `LOCAL_E2E.md`.

From this worktree:

```sh
bash scripts/tailnet.sh up
bash scripts/tailnet.sh status
bash scripts/tailnet.sh down
```

`up` prints the address and credential-file path. On a Tailscale-connected device, open the printed `http://<Tailscale-IP>:18765` address. The browser's initial authentication prompt and Mayyam's own login both use the username and password stored in `.mayyam-tailnet/credentials.txt` on the Mac. That directory contains generated secrets and is excluded from Git. Keep it private and back it up securely if the deployment data matters; losing the encryption key can make stored connection credentials unreadable. `down` retains the separate database volume and local credentials.

Run `up` again after building a new backend in the isolated worktree to copy the new binary and rebuild the frontend. Docker's restart policy restarts the services, but after a Mac reboot Tailscale must be connected and its address present for the host-port binding to work; use `up` again if necessary. If the address changes, `up` rebuilds the frontend for the new address.

This is a testing deployment, not a production security boundary. Public self-registration is blocked at the proxy, the initial admin password and JWT/encryption secrets are generated locally, and the web page has an additional HTTP Basic prompt. The API uses its own bearer authentication. Traffic is HTTP inside the encrypted Tailscale connection; the URL itself does not provide HTTPS. Anyone given these credentials can access the app's connected resources, and authorization gaps identified in the code review remain. Initial migrations include sample AWS resources; dashboard statistics and other unfinished screens may also contain sample values. Do not treat them as observed infrastructure.

Verified so far: the login page, application login, protected profile and database-list API, and the PostgreSQL inventory workflow in the separate end-to-end stack. Other integrations and access from a second device require their own validation.
