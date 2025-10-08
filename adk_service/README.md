# ADK Agent Runner

Lightweight Python entrypoint that bridges the Tauri backend with the Google
Agent Development Kit (ADK).

## Setup

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt
cp .env.example .env
# add GOOGLE_API_KEY (or Vertex AI credentials) to .env
```

Set the following environment variables before launching the Tauri app:

```bash
export ADK_PYTHON="$(pwd)/.venv/bin/python"
export ADK_RUNNER_PATH="$(pwd)/agent_runner.py"
export GOOGLE_API_KEY="<AIza...>"
```

Optional overrides:

- `ADK_SUMMARIZER_MODEL`
- `ADK_CONCEPT_MODEL`
- `ADK_GENERATOR_MODEL`

## Usage

The Rust backend invokes the runner automatically. You can test manually:

```bash
$ADK_PYTHON agent_runner.py summarizer /path/to/notes.md
```

The script prints a JSON envelope:

```json
{"data": {...}, "error": null}
```

Errors are returned in the `error` field and the desktop app falls back to its
heuristic pipeline.
