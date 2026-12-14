# Contributing to litePanel

Thanks for helping. litePanel has one rule above all: **stay fast and light.** Every change is judged by what it costs in binary size, memory and page weight.

## Before you start

- **Open an issue first** for anything larger than a small fix, so we can agree on the approach.
- **Keep the core small.** If a feature is not needed to manage the server and its accounts, it belongs in an addon.
- **Add no new dependency** without a good reason. Say in the pull request what it adds to the binary size.

## Development

You need Rust (stable) with the `x86_64-unknown-linux-musl` target, `musl-tools`, and [Bun](https://bun.sh).

```sh
cd web && bun install && bun run build && cd ..   # type check, Vite build, gzip, size check
# cd web && bun run dev    # live interface on :5173, API proxied to LP_API (default https://localhost:8899)
cargo build                 # debug build
cargo test                  # unit tests
./scripts/build.sh          # release binary, with the size checks
```

Test on a throwaway server or container, never on a production server. To install your build there:

```sh
LP_BINARY=./dist/litepanel-x86_64-linux bash install.sh
```

## Code layout

| Path | What |
|---|---|
| `src/agent.rs` | root agent: the only code that runs as root |
| `src/addons.rs` | addon manifest, signed registry, install, hooks and actions |
| `src/proto.rs` | the list of operations the agent accepts |
| `src/panel/` | HTTP API, authentication, accounts, domains, system pages |
| `src/cli.rs` | command-line tools |
| `src/install.rs` | `litepanel install`, `uninstall` and `quota-setup`: server setup and removal |
| `web/src/` | SolidJS interface (TypeScript, TSX); all CSS lives in `style.css` |
| `install.sh`, `uninstall.sh` | download the binary and run `litepanel install` or `uninstall` |

## Rules for changes

- **New root operations** go in `proto.rs` and `agent.rs`. The agent checks every input again, even if the panel already did, and never builds shell commands from input.
- **New features that aren't core** become addons in [litepanel-addons](https://github.com/toscani-tenekeu/litepanel-addons).
- **New API routes** check the caller's level (`require_admin`, `require_manager`, `can_manage`) and write to the activity log when they change something.
- **Interface text** is short and plain. No emoji.
- **Pull requests** describe what changed and how you tested it, with a screenshot for interface changes.

## License

By contributing, you agree that your work is released under the [AGPL-3.0](LICENSE).

## Translations

The interface is written in English; English text is the key. To translate:

- Wrap new interface text in `t('...')` from `src/i18n.ts`. Values go in placeholders: `t('Welcome back, {0}.', [name])`. Toasts, confirm dialogs and server errors are translated where they are shown, so plain English strings there are enough.
- Each language is `web/src/locales/<code>.ts`, a map from the English text to the translation. A missing entry shows the English text.
- To add a language, copy `locales/fr.ts`, translate the values, and add the code to `languages` and `loaders` in `src/i18n.ts`. It is downloaded only by people who pick it, so it does not slow the panel down for anyone else.
