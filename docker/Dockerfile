FROM rust:bookworm AS builder
WORKDIR /app/gallery-backend
COPY gallery-backend/Cargo.toml gallery-backend/Cargo.lock ./
COPY gallery-backend/src ./src
ARG BUILD_TYPE=release
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/gallery-backend/target \
    set -eu; \
    profile="${BUILD_TYPE}"; \
    if [ "$profile" = debug ]; then profile=dev; fi; \
    cargo build --locked --profile "$profile" --bin urocissa; \
    cp "target/${BUILD_TYPE}/urocissa" /app/urocissa

FROM node:24-bookworm-slim AS frontend-builder
WORKDIR /app/gallery-frontend
COPY gallery-frontend/package.json gallery-frontend/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY gallery-frontend/ ./
RUN npm run build:only

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates ffmpeg libssl3 \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app/gallery-backend
COPY --from=builder /app/urocissa ./urocissa
COPY --from=frontend-builder /app/gallery-frontend/dist /app/gallery-frontend/dist
COPY --from=frontend-builder /app/gallery-frontend/public /app/gallery-frontend/public

# The backend uses <XDG_DATA_HOME>/urocissa in installed mode.
ENV HOME=/tmp XDG_DATA_HOME=/app
RUN mkdir /data && ln -s /data /app/urocissa
COPY --chmod=755 docker/entrypoint.sh /entrypoint.sh
EXPOSE 5673
# Both backend workers handle Ctrl-C to drain pending writes.
STOPSIGNAL SIGINT
ENTRYPOINT ["/entrypoint.sh"]
