# syntax=docker/dockerfile:1

# ── Build stage ───────────────────────────────────────────────────────────────
# Runs natively on the build host (amd64) and cross-compiles to the target
# architecture with cargo-zigbuild (no QEMU emulation of the Rust compiler).
# Produces a fully static musl binary.
FROM --platform=$BUILDPLATFORM ghcr.io/rust-cross/cargo-zigbuild:0.25.0 AS builder

ARG TARGETPLATFORM
WORKDIR /app

# Map the Docker target platform to a Rust musl target triple.
RUN case "$TARGETPLATFORM" in \
      "linux/amd64")  echo "x86_64-unknown-linux-musl"      > /tmp/target ;; \
      "linux/arm64")  echo "aarch64-unknown-linux-musl"     > /tmp/target ;; \
      "linux/arm/v7") echo "armv7-unknown-linux-musleabihf" > /tmp/target ;; \
      *) echo "unsupported platform: $TARGETPLATFORM" >&2; exit 1 ;; \
    esac && rustup target add "$(cat /tmp/target)"

COPY Cargo.toml Cargo.lock ./
COPY src ./src

RUN cargo zigbuild --release --locked --target "$(cat /tmp/target)" \
    && cp "target/$(cat /tmp/target)/release/cloudflare-ddns" /tmp/cloudflare-ddns

# ── Runtime stage ─────────────────────────────────────────────────────────────
FROM alpine:3.20

RUN apk add --no-cache ca-certificates tzdata \
    && addgroup -S ddns && adduser -S ddns -G ddns \
    && mkdir -p /data && chown ddns:ddns /data

COPY --from=builder /tmp/cloudflare-ddns /usr/local/bin/cloudflare-ddns

# OCI image metadata — injected by CI (see .github/workflows/release-and-docker.yml).
ARG VERSION="unknown"
ARG VCS_REF="unknown"
ARG BUILD_DATE="unknown"
ARG DESCRIPTION="Dynamic DNS updater for Cloudflare, optimized for homelabs and Raspberry Pi"

LABEL org.opencontainers.image.title="Cloudflare DDNS" \
    org.opencontainers.image.description="${DESCRIPTION}" \
    org.opencontainers.image.version="${VERSION}" \
    org.opencontainers.image.revision="${VCS_REF}" \
    org.opencontainers.image.created="${BUILD_DATE}" \
    org.opencontainers.image.source="https://github.com/Negri234279/cloudflare-ddns" \
    org.opencontainers.image.licenses="MIT"

ENV TZ=Europe/Madrid \
    CF_TTL=1 \
    CF_PROXIED=false \
    CF_INTERVAL=300 \
    CF_RECORD_TYPE=A \
    CF_STATE_FILE=/data/last_ip \
    METRICS_ADDR=0.0.0.0:8080

USER ddns
VOLUME ["/data"]

# Prometheus scrapes /metrics here; the HEALTHCHECK probes /healthz.
EXPOSE 8080

# Liveness check: the binary's `healthcheck` subcommand GETs the local /healthz.
HEALTHCHECK --interval=60s --timeout=5s --start-period=20s --retries=3 \
    CMD ["/usr/local/bin/cloudflare-ddns", "healthcheck"]

ENTRYPOINT ["/usr/local/bin/cloudflare-ddns"]
