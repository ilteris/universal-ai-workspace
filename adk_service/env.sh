# Usage: source env.sh

if [ -n "${BASH_SOURCE:-}" ]; then
  _SCRIPT_PATH="${BASH_SOURCE[0]}"
elif [ -n "${(%):-%x}" ]; then
  _SCRIPT_PATH="${(%):-%x}"
else
  _SCRIPT_PATH="$0"
fi

SCRIPT_DIR="$(cd "$(dirname "$_SCRIPT_PATH")" && pwd)"
export ADK_PYTHON="$SCRIPT_DIR/.venv/bin/python"
export ADK_RUNNER_PATH="$SCRIPT_DIR/agent_runner.py"
if [ -f "$SCRIPT_DIR/.env" ]; then
  set -a
  source "$SCRIPT_DIR/.env"
  set +a
fi
