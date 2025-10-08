# Universal AI Workspace — Build Summary

## Core Application Architecture
- Desktop app built with **Tauri 2** backend (Rust) and **Vue 3 + Vite** frontend.
- Local Git-friendly workspace rooted in a user-selectable directory (`data/raw`, `data/structured`, `data/final`).
- Workspace configuration stored in `settings.json`; UI offers a Settings panel with inline workspace badge and path editor.
- File-system operations, artifact listing, and markdown rendering handled in Rust (`workspace.rs`, `structured.rs`, `generator.rs`).
- Vue UI renders dashboards for ingestion, summaries, knowledge graph deltas, deliverables, and provides a modal viewer for any file via a backend `read_file_contents` command.

## Heuristic Pipeline (Fallback)
- **Ingestion** stores canonical Markdown notes with human-readable timestamps.
- **Structured summaries** derive executive/detailed/action Items.
- **Knowledge graph** heuristics extract entities/relationships/tags.
- **Deliverable generator** synthesizes Markdown reports and HTML previews using `pulldown-cmark`.
- All artifacts record whether ADK was used and expose the badge/UI metadata for display.

## Google ADK (Gemini) Integration
- Python bridge (`adk_service/agent_runner.py`) defines three Gemini agents (summarizer, concepts, generator) using ADK 1.15.x.
- Virtual environment under `adk_service/.venv/`; `env.sh` exports `ADK_PYTHON`, `ADK_RUNNER_PATH`, and loads `.env` with API keys/models.
- Rust `adk.rs` spawns the runner, captures structured JSON, and stores every response in `<note>/adk_output/<agent>_<timestamp>.json`.
- Asynchronous execution via `spawn_blocking` keeps the Tauri runtime responsive.
- Logs: `INFO` when Gemini succeeds, `WARN` when falling back; UI badges reflect ADK usage.
- Frontend buttons (`ADK JSON`) open the raw agent responses inside the in-app viewer.

## UI Experience
- Ingestion form with live Markdown preview and optional ADK toggles.
- Raw entry list shows filesize, ADK badge, and direct links to summarized/concept/deliverable outputs + ADK artifacts.
- Summaries, graph deltas, and deliverables panels display ADK status, raw JSON buttons, and inline metadata.
- Modal viewer overlay reads files through Tauri to avoid sandbox issues; workflow overview collapses behind Settings for a focused dashboard.

## Developer Experience & Tooling
- `README.md` documents setup: bun install, Tauri dev loop, optional ADK instructions (`source adk_service/env.sh`).
- `.gitignore` excludes ADK venv, `.env`, and generated `adk_output` directories.
- Cargo dependencies expanded (`thiserror`, `tracing`, `pulldown-cmark`, `chrono`) to support logging, formatting, and time handling.
- Logging hooks (`info!`/`warn!`) track ADK usage and fallback events for debugging.

## Remaining Notes
- For ADK to run: `source adk_service/env.sh` before launching Tauri.
- Workspace permissions updated to allow inline viewing; external `open` buttons replaced by the in-app viewer.
- Fallback heuristics remain the default if ADK errors or environment variables are absent.
