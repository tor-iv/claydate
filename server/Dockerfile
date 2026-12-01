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
# scratch has no mkdir/chown: pre-create the volume mount owned by 1001 so a
# fresh volume is writable
RUN mkdir -p /out/app/data/uploads

FROM scratch
COPY --from=build /src/target/release/claydate-api /claydate-api
COPY --from=build --chown=1001:1001 /out/app /app
# Same uid/gid the Node image used, so the existing claydata volume stays writable
USER 1001:1001
ENV API_ADDR=0.0.0.0:3001 \
    DB_PATH=/app/data/claydate.db \
    DATA_DIR=/app/data/uploads \
    CLAYDATE_ENV=production
EXPOSE 3001
ENTRYPOINT ["/claydate-api"]
