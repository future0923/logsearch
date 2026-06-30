# Desktop App

LogSearch desktop uses Tauri with the shared Rust core. The primary workflow is a
temporary log workbench: drag log files or folders into the window, then search
immediately. Saved config is only the persistence layer behind the workbench.

```text
Desktop Vue UI -> Tauri commands -> log-search-core
Web Vue UI     -> Axum HTTP API  -> log-search-core
```

## Development

Verify Rust:

```bash
cargo test --workspace
cargo check --manifest-path desktop/src-tauri/Cargo.toml
```

Verify frontend:

```bash
cd frontend
npm install
npm run build
npm run lint
```

Run the desktop app:

```bash
cd desktop
npm install
npm run dev
```

The desktop app stores its generated config and index data in the system app data directory. If `config.toml` is not present there, it starts with an empty profile and an app-managed index directory.

## Workbench behavior

- Dragging files adds them as file sources.
- Dragging folders adds them as recursive directory sources.
- The UI can clear the current workbench, which removes all configured sources and rebuilds local scan state.
- The desktop UI talks to `log-search-core` through Tauri commands; it does not run a local HTTP server.
