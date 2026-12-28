# Contributing

## Setup

```bash
npm install
npm run tauri dev
```

## Checks before a PR

```bash
npm run typecheck
npm run lint
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

## Scope guidance

- Keep Redmine write paths behind approval in `submission`
- Prefer exact JIRA-reference matching over fuzzy title matching
- Do not invent hours in parsers or AI helpers
