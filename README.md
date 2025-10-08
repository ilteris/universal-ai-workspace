# Universal AI Workspace

Hybrid Tauri desktop application that orchestrates a local, version-controlled
knowledge base and a fleet of AI agents. Notes are ingested as Markdown under
`data/raw/`, enrichment agents produce structured JSON, and a generator agent
creates review-ready Markdown deliverables.

The workspace ships with heuristics for offline operation and optional
integration with the [Google Agent Development Kit (ADK)](https://github.com/GoogleCloudPlatform/agent-starter-pack)
for high-quality Gemini-based summarisation, concept extraction, and
deliverable synthesis.

## Prerequisites

- Rust toolchain (edition 2021)
- Node.js/Bun for the Vue frontend
- Python 3.10+ (optional, required for ADK integration)

## Running the app

```bash
# install JS deps
bun install

# start Tauri dev loop
bun run tauri dev
```

Results are stored under the workspace root (default is the Tauri app data
directory; configure a custom path from **Settings** in the UI).

## Optional: Google ADK integration

The app can delegate summarisation, concept extraction, and deliverable
generation to Gemini models via ADK.

1. **Install dependencies**

   ```bash
   cd adk_service
   python3 -m venv .venv
   source .venv/bin/activate
   pip install -r requirements.txt
   cp .env.example .env  # add your API key
   ```

2. **Configure environment variables** (in the shell that launches Tauri):

   ```bash
   source adk_service/env.sh
   ```

   Optional overrides (defaults to `gemini-2.5-flash` for all agents):

   - `ADK_SUMMARIZER_MODEL`, `ADK_CONCEPT_MODEL`, `ADK_GENERATOR_MODEL`
   - Vertex AI settings: `GOOGLE_GENAI_USE_VERTEXAI=1`, `GOOGLE_CLOUD_PROJECT`,
     `GOOGLE_CLOUD_LOCATION`

3. **Restart the Tauri app.** When ADK is configured successfully the backend
   executes the Python runner for each agent. If ADK is unavailable the Rust
   heuristics continue to operate.

The ADK runner returns JSON payloads with `data` or `error`. Any error results
in a logged warning and the system transparently falls back to built-in
heuristics.

## Workspace Permissions

The Tauri opener plugin is configured to allow `open_path` inside standard user
directories (`$HOME`, `$APPDATA`, `$DOCUMENT`, `$DOWNLOAD`). If you store the
workspace outside these roots, extend the scope in `src-tauri/capabilities/default.json`.

## Development tips

- `cargo check` should be run from `src-tauri/`
- `ADK_RUNNER_PATH` and `ADK_PYTHON` are optional; omit to use the heuristic agents
- Use `npm run build` to validate the Vue bundle
