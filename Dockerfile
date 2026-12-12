# syntax=docker/dockerfile:1
# swb server: API, web UI and simulator. The part catalog is generated from your game files and
# is not in the image: mount it at /data/catalog/catalog.json (docker-compose.yml does).
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# Cache the registry and target dir between builds; copy the binary out of the cache mount.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p swb && cp target/release/swb /swb

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libstdc++6 ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /data swb \
    && mkdir -p /data/db /data/catalog && chown -R swb /data
COPY --from=build /swb /usr/local/bin/swb
COPY examples /data/examples
COPY vehicles /data/vehicles
WORKDIR /data
USER swb
ENV SWB_CATALOG=/data/catalog/catalog.json
EXPOSE 8770
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s \
    CMD bash -c 'exec 3<>/dev/tcp/127.0.0.1/8770' || exit 1
ENTRYPOINT ["swb"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8770", "--db", "/data/db/workspace.db"]
