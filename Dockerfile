# syntax=docker/dockerfile:1
# swb server: API, web UI and simulator. The part catalog is generated from your game files and
# is not in the image: mount it at /data/catalog/catalog.json (docker-compose.yml does).
FROM rust:1-bookworm AS build
# MinGW for the Windows CLI (swb.exe), offered for download by the server.
RUN apt-get update && apt-get install -y --no-install-recommends g++-mingw-w64-x86-64 \
    && rm -rf /var/lib/apt/lists/* && rustup target add x86_64-pc-windows-gnu
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# The address the downloadable CLI talks to by default (docker-compose.yml passes the LAN one).
ARG SWB_DEFAULT_SERVER=
# Cache the registry and target dir between builds; copy the binaries out of the cache mount.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p swb && cp target/release/swb /swb \
    && CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-args=-static -C strip=symbols" \
       cargo build --release -p swb --target x86_64-pc-windows-gnu \
    && mkdir -p /downloads \
    && cp target/x86_64-pc-windows-gnu/release/swb.exe /downloads/swb.exe \
    && strip -o /downloads/swb-linux /swb

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libstdc++6 ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /data swb \
    && mkdir -p /data/db/telemetry /data/catalog && chown -R swb /data
COPY --from=build /swb /usr/local/bin/swb
COPY --from=build /downloads /usr/local/share/swb/downloads
COPY examples /data/examples
COPY vehicles /data/vehicles
WORKDIR /data
USER swb
ENV SWB_CATALOG=/data/catalog/catalog.json
ENV SWB_DOWNLOADS=/usr/local/share/swb/downloads
EXPOSE 8770
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s \
    CMD bash -c 'exec 3<>/dev/tcp/127.0.0.1/8770' || exit 1
ENTRYPOINT ["swb"]
CMD ["serve", "--host", "0.0.0.0", "--port", "8770", "--db", "/data/db/workspace.db"]
