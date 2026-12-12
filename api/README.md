# manna-api

Rust backend for Manna DLS (Phase 1: AI-assisted lesson preparation). axum 0.8 + sqlx 0.8
(PostgreSQL 17 + pgvector). The API contract is `../docs/API.md`; the design is
`../docs/BLUEPRINT.md`.

One binary, `manna-api`: serves `/api/*` and the built frontend from `STATIC_DIR`
(any other non-`/api` path falls back to `index.html`). Migrations in `migrations/` are
embedded at compile time and run on startup.

## Run locally

```bash
# Postgres with pgvector (once)
docker run -d --name manna-pg -e POSTGRES_USER=manna -e POSTGRES_PASSWORD=manna \
  -e POSTGRES_DB=manna -p 127.0.0.1:55432:5432 pgvector/pgvector:pg17

export DATABASE_URL=postgres://manna:manna@127.0.0.1:55432/manna
export AI_PROVIDER=fake                 # deterministic offline AI; or none
# Signing in needs Google: GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, GOOGLE_REDIRECT_URI,
# IDENTITY_KEY and ADMIN_BOOTSTRAP_EMAIL (see the root README,「Google 登入」).
cargo run
curl localhost:8080/api/health          # {"db":true,"ok":true}
```

On an empty database the Google account of `ADMIN_BOOTSTRAP_EMAIL` becomes the PI (`PI-001`) on
its first sign-in; everyone else registers with Google (docs/API.md「Google 登入」).

## Test

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
DATABASE_URL=postgres://manna:manna@127.0.0.1:55432/manna cargo test
```

Integration tests (`tests/accounts_home_misc/api.rs`, `tests/accounts_home_misc/onboarding.rs`, `tests/accounts_home_misc/teach_record.rs`) create a throwaway database `test_<random>` per test on the
`DATABASE_URL` server, run the migrations, and drop it afterwards (`WITH (FORCE)`), so they run
in parallel. The role needs `CREATEDB`, and the server needs the `vector` extension
(`pgvector/pgvector:pg17`). Without `DATABASE_URL` the integration tests are skipped, except
when `CI` is set, where they fail. Tests always use the fake AI provider; no network calls.

## Environment variables

| Variable | Default | Notes |
|---|---|---|
| `DATABASE_URL` | – (required) | |
| `PORT` | `8080` | listens on `0.0.0.0` |
| `STATIC_DIR` | `./web-dist` | built frontend; a missing directory only yields 404s |
| `AI_PROVIDER` | `none` | `anthropic` \| `openai_compatible` \| `fake` \| `none` (`none` → AI endpoints answer `status: "disabled"`) |
| `AI_MODEL` | `claude-opus-5-5` (anthropic), `fake-model` (fake) | required for `openai_compatible` |
| `AI_EFFORT` | `medium` | anthropic `output_config.effort`: `low`…`max` |
| `AI_TIMEOUT_SECS` | `60` | per provider call; a timeout pauses AI (status `timeout`), no retry on another model |
| `ANTHROPIC_API_KEY` | – | required for `anthropic` |
| `OPENAI_COMPAT_BASE_URL` | – | required for `openai_compatible` (NCHC); `…/v1`, we POST `{base}/chat/completions` |
| `OPENAI_COMPAT_API_KEY` | – | optional bearer token |
| `DEMO_MODE` | `false` | shown by `/api/config`; **required** for `anthropic` |
| `ADMIN_BOOTSTRAP_EMAIL` | – | while there is no `PI-001`, the Google account with this Email becomes `PI-001` (pi, general) on its first sign-in |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URI` | – | Google sign-in, the only way in; all three or none |
| `IDENTITY_KEY` | – | 32 bytes, base64: encrypts the stored Emails. Required with Google sign-in; back it up |
| `RAG_TOP_K` | `8` | knowledge items retrieved per suggestion request |
| `EMBEDDING_PROVIDER` | `none` | `openai_compatible` \| `fake` \| `none`: semantic index for hybrid retrieval. Invalid settings disable it with a warning instead of failing startup |
| `EMBEDDING_BASE_URL` | – | required for `openai_compatible`; we POST `{base}/embeddings` |
| `EMBEDDING_API_KEY` | – | bearer token (NCHC: separate from the chat key); never logged |
| `EMBEDDING_MODEL` | `embeddinggemma-2` (`fake-embedding` for fake) | |
| `EMBEDDING_DIMS` | `768` (`64` for fake) | must match the model's output |
| `EMBEDDING_QUERY_TIMEOUT_MS` | `2500` | per-request budget for the query vector; past it retrieval is keyword-only |
| `EMBEDDING_TIMEOUT_SECS` | `60` | per batch of the background indexing job |
| `OCR_PROVIDER` | `none` (`fake` when `AI_PROVIDER=fake`) | `openai_compatible` \| `fake` \| `none`: OCR of scanned PDFs, photos and broken text layers (docs/API.md Phase 2.10). Invalid settings disable it with a warning |
| `OCR_BASE_URL`, `OCR_API_KEY` | `EMBEDDING_BASE_URL`, `EMBEDDING_API_KEY` | we POST `{base}/chat/completions` with one page image; the key is never logged |
| `OCR_MODEL` | `chandra-ocr-2` | |
| `OCR_TIMEOUT_SECS` | `120` | per page request (retried once on a timeout or 5xx) |
| `OCR_MAX_PAGES` | `40` | pages read per file; the rest is skipped with a note |
| `OCR_CONCURRENCY` | `2` | pages read at once across the server (also files worked on at once) |
| `RUST_LOG` | `info,tower_http=info` | tracing filter |

**Hard rule:** `AI_PROVIDER=anthropic` without `DEMO_MODE=true` refuses to start. The spec
forbids sending real teacher data to overseas APIs; Anthropic is for the demo environment only.

## Layout

Application/provider dependency rules and the refactoring boundaries: [ARCHITECTURE.md](../docs/ARCHITECTURE.md).

| Path | What |
|---|---|
| `src/main.rs` | config → connect → migrate → serve |
| `src/lib.rs` | `AppState`, `build_app` (API router + SPA static files) |
| `src/config.rs` | env parsing and validation |
| `src/auth.rs` | bearer sessions (SHA-256 of tokens only), role checks |
| `src/google_login.rs`, `src/identity.rs` | Google sign-in and registration; Email encryption and hashing |
| `src/routes/` | `units` (incl. prep route), `core` (CoRe + assist), `lessons` (versions, links, SIOP), `suggestions` (RAG), `materials` (pasted unit materials, 教材優先 candidates), `preferences` (onboarding P1–P6), `feedback` (decisions, scaffold events, teacher cases), `admin` (incl. settings) |
| `src/preferences.rs`, `src/settings.rs` | preference question set + answer types; `app_settings` (`route_choice_enabled`) |
| `src/ai/` | provider abstraction: `anthropic` (raw HTTP), `openai` (compatible), `fake`; `schemas` (structured output); `pipeline` (log → call → check → regenerate once → blocked/shown/timeout/error) |
| `src/checks.rs` | automatic output checks (citations, track, language, 大考-level ↔ CEFR/grade heuristic, pasteable-answer heuristic, single question) |
| `src/retrieval.rs` | keyword retrieval (English words + CJK bigrams), track-filtered; hybrid ranking (`fuse`: weighted RRF with embedding similarity) with keyword fallback; `retrieval_logs` |
| `src/embedding.rs`, `src/kb_embeddings.rs` | embedding provider (`openai_compatible`, deterministic `fake`, query cache, timeouts); what is embedded per item and the background indexing job (`knowledge_embeddings`, `embedding_jobs`) |
| `src/prompts.rs` | prompt versions from `prompt_versions`, `{{placeholder}}` rendering; required context (class profile, length preference…) is appended when a template lacks its placeholder; `redacted` keeps deletable text (materials, 我的範例) out of AI input snapshots |
| `migrations/` | `0001_init.sql` schema, `0002_seed.sql` prompts v1, scaffolds, DEMO SIOP/knowledge items, `0003_onboarding.sql` preferences, settings, prep routes, step fields, prompts v2 + `material_focuses`, SC-MATERIAL/SC-PREF/SC-CONTEXT |

### Fake provider markers (tests)

Text in the request (e.g. a lesson `request_note` or a CoRe answer) containing `FAKE_TIMEOUT`,
`FAKE_ERROR`, `FAKE_REFUSAL`, `FAKE_BLOCK` (fails checks on both attempts), `FAKE_BLOCK_ONCE`
(fails once, regeneration passes) or `FAKE_KB_EMPTY` simulates that outcome; `FAKE_NO_DIFF`
leaves the plan-suggestion differentiation fields null. Material candidates quote sentences of
the pasted material verbatim (put a marker in the material text to trigger a failure).

### Seed content

`0002_seed.sql` knowledge items (`DEMO-*`) and SIOP features (「（示範）」) are placeholders,
not official sources. Replace them with the PI's material through
`POST /api/admin/knowledge/import`.
