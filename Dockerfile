# syntax=docker/dockerfile:1.7
# Single image: React static build served by the Rust API.

# ---------- frontend ----------
FROM node:22-bookworm-slim AS web
WORKDIR /src/web
RUN corepack enable && corepack prepare pnpm@11.20.0 --activate
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

# ---------- backend dependencies ----------
# All Rust stages inherit the same toolchain. Keep dependency artifacts in image layers:
# external BuildKit caches do not export the contents of RUN cache mounts.
# Pinned, so a new upstream image does not recompile every dependency on an unrelated PR. Keep the
# version equal to rust-toolchain.toml (CI tests with that one); Dependabot updates both together.
FROM rust:1.101.0-bookworm@sha256:2c873f08f668851095c2df73442a1a3097ba696d5a3ad46b05b52b69cf6b2e19 AS chef
RUN cargo install cargo-chef --version 0.1.74 --locked
WORKDIR /src/api

FROM chef AS planner
COPY api/ ./
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS api
COPY --from=planner /src/api/recipe.json recipe.json
# The recipe captures manifests, Cargo.lock and target layout, without source contents.
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY api/ ./
RUN cargo build --release --locked \
 && cp target/release/manna-api /usr/local/bin/manna-api

# ---------- runtime ----------
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates fonts-wqy-microhei poppler-utils poppler-data \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 app \
 && mkdir -p /app/data/materials \
 && chown -R app /app/data
WORKDIR /app
COPY --from=api /usr/local/bin/manna-api /app/manna-api
COPY --from=web /src/web/dist /app/web-dist
# fonts-wqy-microhei: Chinese glyphs for worksheet PDFs (teacher notes); Latin fonts are built in.
# poppler-utils: pdftoppm/pdfinfo render scanned PDF pages for OCR (docs/API.md「Phase 2.10」).
# poppler-data: without it a PDF whose Chinese font is not embedded is drawn without those
# characters (看原檔, OCR, picture descriptions).
ENV STATIC_DIR=/app/web-dist \
    WORKSHEET_CJK_FONT=/usr/share/fonts/truetype/wqy/wqy-microhei.ttc \
    PORT=8080 \
    RUST_LOG=info
USER app
EXPOSE 8080
# The commit this image was built from, reported by /api/health. CI passes it as the
# SOURCE_COMMIT build argument (the docker job in ci.yml, README「部署」);
# without it (a plain local `docker build`) the API falls back to a runtime SOURCE_COMMIT, then
# "unknown". Declared last, so a new commit changes only this layer and no build cache.
ARG SOURCE_COMMIT=""
ENV BUILD_COMMIT=${SOURCE_COMMIT}
CMD ["/app/manna-api"]
