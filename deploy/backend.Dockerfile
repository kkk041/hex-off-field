FROM rust:1-bookworm AS build
WORKDIR /src
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/src ./src
COPY backend/migrations ./migrations
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --create-home app \
    && mkdir -p /app/data && chown app:app /app/data
COPY --from=build /src/target/release/tongzhuo-backend /usr/local/bin/tongzhuo-backend
WORKDIR /app
USER 10001:10001
ENV ROOM_WEB_HOST=0.0.0.0 ROOM_WEB_PORT=8787 ROOM_WEB_DB=/app/data/rooms.sqlite
EXPOSE 8787
ENTRYPOINT ["tongzhuo-backend"]
