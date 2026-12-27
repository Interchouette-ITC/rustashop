# Multi-stage Actix API image. Build tools stay in the builder.
FROM rust:slim-trixie AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    binutils \
    ca-certificates \
    git \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY db ./db
# Compile-time inputs: sandbox/extension fixtures included by the crates,
# the Serenade SSG shop crate (workspace path dependency) and the shared
# storefront templates it renders at build time.
COPY extensions/fixtures ./extensions/fixtures
COPY shops/serenade/ssg ./shops/serenade/ssg
COPY templates/shop/default ./templates/shop/default

ENV CARGO_NET_GIT_FETCH_WITH_CLI=true

# /src/var/log is prepared here so the distroless runtime (no shell) gets a
# log directory writable by the nonroot user (uid 65532).
RUN cargo build --release -p rustashop-api -p rustashop-persist-sqlx \
    && strip target/release/rustashop-api target/release/rustashop-migrate \
    && mkdir -p /src/var/log /src/var/media \
    && chown -R 65532:65532 /src/var

FROM gcr.io/distroless/cc-debian13:nonroot AS runtime

WORKDIR /app

COPY --from=builder /src/target/release/rustashop-api /app/rustashop-api
COPY --from=builder /src/target/release/rustashop-migrate /app/rustashop-migrate
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=builder --chown=65532:65532 /src/var /app/var
# Product images live on a persistent volume mounted at /app/var/media.
COPY --from=builder --chown=65532:65532 /src/var/media /app/var/media
COPY config /app/config

ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
ENV RUSTASHOP_BIND=0.0.0.0:8080
ENV RUSTASHOP_ROOT=/app

EXPOSE 8080

USER nonroot:nonroot

CMD ["/app/rustashop-api"]
