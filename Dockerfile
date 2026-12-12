# Build and run the swb suite. The part catalog is generated from your game files and is not in
# the image: mount it at /data/catalog/catalog.json (see README).
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release -p swb

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends libstdc++6 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/swb /usr/local/bin/swb
COPY examples /data/examples
COPY vehicles /data/vehicles
WORKDIR /data
ENV SWB_CATALOG=/data/catalog/catalog.json
EXPOSE 8770
ENTRYPOINT ["swb"]
CMD ["serve", "--host", "0.0.0.0", "vehicles/bird1_log_v3.xml", "--ground", "16.765"]
