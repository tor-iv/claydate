# ClayDate: one static Rust binary that renders every page, owns the SQLite
# database and serves uploads. No Node at runtime. The browser assets in
# server/assets are prebuilt (pnpm build:assets) and compiled into the binary.
# The image is a drop-in for the old Next.js one: port 3000, uid 1001, data
# in /app/data, same env vars.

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
COPY --from=build /src/target/release/claydate /claydate
COPY --from=build --chown=1001:1001 /out/app /app
USER 1001:1001
ENV ADDR=0.0.0.0:3000 \
    DB_PATH=/app/data/claydate.db \
    DATA_DIR=/app/data/uploads \
    CLAYDATE_ENV=production
EXPOSE 3000
ENTRYPOINT ["/claydate"]
