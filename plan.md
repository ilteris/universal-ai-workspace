# Next Steps

1. **ADK Stability & Monitoring**
   - Surface ADK errors in the UI instead of silent fallbacks.
   - Offer a retry button when ADK fails.
   - Add telemetry or metrics around ADK latency and failure rate.

2. **Agent Prompt Customization**
   - Externalize ADK agent instructions/models into config files or UI controls.
   - Support multiple agent presets per workflow stage.

3. **Workspace Enhancements**
   - Provide one-click migration/cleanup for legacy data folders.
   - Add optional Git integration (status, commits, diff view) for generated artifacts.
   - Support per-project settings beyond the path (e.g., default models, badges).

4. **UI & UX Improvements**
   - Persist modal viewer state across navigation and add syntax highlighting for JSON.
   - Add search/filter across raw entries, summaries, deltas, and deliverables.
   - Show ADK usage history/timeline for each artifact.

5. **Testing & Tooling**
   - Add automated tests for command handlers and ADK fallbacks.
   - Provide lint/format scripts (Rust + Vue) in the Makefile or package scripts.
   - Document troubleshooting for ADK (env vars, rate limits, runner errors).

6. **Deployment**
   - Package for production (code signing, updater configuration).
   - Provide CI/CD pipeline to ensure formatting/builds stay green.

