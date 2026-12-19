#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
# Sync cloudflare-ddns's infra into a pi-infra checkout, per the agreed CONTRACT.
#
# Used by .github/workflows/sync-pi-infra.yml (CI) and runnable locally to test:
#   scripts/sync-pi-infra.sh /path/to/pi-infra
#
# CONTRACT — source → dest (what the central pi-infra repo consumes). prod's
# compose mounts ./observability, so both land side-by-side under
# apps/cloudflare-ddns/ to keep that relative path valid:
#   infra/prod/                                   → apps/cloudflare-ddns/
#   infra/observability/ (minus grafana/)         → apps/cloudflare-ddns/observability/
#   infra/observability/grafana/dashboards/*.json → core/grafana/dashboards/cloudflare-ddns/
#   infra/observability/grafana/provisioning/datasources/datasources.yaml
#                                                 → core/grafana/provisioning/datasources/cloudflare-ddns.yml
#
# NOT synced:
#   - real secrets (only *.env.example is tracked / copied).
#   - infra/dev (never runs on the Pi).
#   - the root docker-compose.yml include line is wired idempotently below.
# ─────────────────────────────────────────────────────────────────────────────
set -euo pipefail

SRC_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:?usage: sync-pi-infra.sh <pi-infra-checkout-dir>}"
DEST="$(cd "$DEST" && pwd)"

APP="cloudflare-ddns"

log() { printf '[sync] %s\n' "$*"; }

# Mirror a dir (prune files removed at source). Prefer rsync (CI); cp fallback for
# local runs without rsync. Real *.env secrets are never copied nor pruned. Extra
# rsync excludes can be passed as trailing args (directory excludes only in the
# cp fallback).
mirror_dir() {
  local src="$1" dst="$2"; shift 2
  mkdir -p "$dst"
  if command -v rsync >/dev/null 2>&1; then
    rsync -a --delete --exclude '*.env' "$@" "$src/" "$dst/"
  else
    cp -r "$src/." "$dst/"
    find "$dst" -type f -name '*.env' ! -name '*.env.example' -delete 2>/dev/null || true
    while [ "$#" -gt 0 ]; do
      if [ "$1" = "--exclude" ]; then
        rm -rf "$dst/${2%/}"; shift 2
      else
        shift
      fi
    done
    log "  (rsync absent: cp fallback — no stale-file pruning beyond excludes)"
  fi
}

# 1) App stack → apps/<app>/
log "app stack: infra/prod/ → apps/$APP/"
mirror_dir "$SRC_ROOT/infra/prod" "$DEST/apps/$APP/"

# 2) Shared obs configs (minus grafana/, which goes to core) → apps/<app>/observability/
log "obs configs: infra/observability/ (minus grafana) → apps/$APP/observability/"
mirror_dir "$SRC_ROOT/infra/observability" "$DEST/apps/$APP/observability" --exclude 'grafana/'

# 3) App dashboards → core/grafana/dashboards/<app>/
log "dashboards → core/grafana/dashboards/$APP/"
mirror_dir "$SRC_ROOT/infra/observability/grafana/dashboards" \
           "$DEST/core/grafana/dashboards/$APP"

# 4) App datasource → core/grafana/provisioning/datasources/<app>.yml
log "datasource → core/grafana/provisioning/datasources/$APP.yml"
mkdir -p "$DEST/core/grafana/provisioning/datasources"
cp "$SRC_ROOT/infra/observability/grafana/provisioning/datasources/datasources.yaml" \
   "$DEST/core/grafana/provisioning/datasources/$APP.yml"

# Wire the app into the root include (idempotent).
if [ -f "$DEST/docker-compose.yml" ]; then
  if ! grep -qF "apps/$APP/docker-compose.yml" "$DEST/docker-compose.yml"; then
    sed -i "/-[[:space:]]*core\/docker-compose.yml/a\\  - apps/$APP/docker-compose.yml" "$DEST/docker-compose.yml"
    log "added include: - apps/$APP/docker-compose.yml to root docker-compose.yml"
  fi
else
  log "WARNING: $DEST/docker-compose.yml not found — cannot wire the include."
fi

log "done."
