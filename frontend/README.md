# Mayyam frontend

Install Node.js 22.12 or later and run `npm ci --legacy-peer-deps --ignore-scripts`
in this directory. The Vite server uses loopback and fails if the selected
port is occupied. Only the development container listens on all container
interfaces. Use the isolated worktree launcher for full-stack testing.

```sh
API_PROXY_TARGET=http://127.0.0.1:8085 PORT=3001 npm start
CI=true npm test -- --watchAll=false
npm run build
```

The build writes `build/` with hashed files under `static/`. Leave
`REACT_APP_API_URL` empty for same-origin managed deployments. For a split
development setup, set `API_PROXY_TARGET` to the backend URL. Never put secrets
in frontend environment variables. See [the release runbook](../deploy/README.md).
