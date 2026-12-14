#!/bin/sh
set -eu
# Executed only by the local database image on first initialization.
psql -Xq -U postgres -d postgres -v ON_ERROR_STOP=1 <<'SQL'
CREATE TEMP TABLE credential (value text);
\copy credential FROM '/run/secrets/db-password'
SELECT format('CREATE ROLE mayyam LOGIN PASSWORD %L', value) FROM credential \gexec
CREATE DATABASE mayyam OWNER mayyam;
REVOKE CONNECT ON DATABASE mayyam FROM PUBLIC;
GRANT CONNECT ON DATABASE mayyam TO mayyam;
SQL
