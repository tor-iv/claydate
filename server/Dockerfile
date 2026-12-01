# syntax=docker/dockerfile:1
# ClayDate API: a single static binary (~10 MB image, a few MB of RAM idle).
# Build context is the repo root: docker build -f server/Dockerfile .

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
# Cache dependencies separately from app code
COPY server/Cargo.toml server/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -rf src
COPY server/ ./
RUN touch src/main.rs && cargo build --release --locked

FROM scratch
COPY --from=build /src/target/release/claydate-api /claydate-api
# Same uid/gid the Node image used, so the existing claydata volume stays writable
USER 1001:1001
ENV API_ADDR=0.0.0.0:3001 \
    DB_PATH=/app/data/claydate.db \
    DATA_DIR=/app/data/uploads \
    CLAYDATE_ENV=production
EXPOSE 3001
ENTRYPOINT ["/claydate-api"]
