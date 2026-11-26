# meraki-cli

Fast, terminal-native Rust client for **Meraki Education** with full read/write support, configurable auth storage, an interactive Ratatui TUI (mouse tracking, command palette, hotkeys, inline `:` REPL), a standalone REPL, and a full scriptable CLI.

Landing page: [earth1283.github.io/meraki-cli](https://earth1283.github.io/meraki-cli/)

## Installation

### Prebuilt Nightly™ binaries

Every push to `main`/`master` updates the `nightly` prerelease via [Nightly Release](.github/workflows/nightly.yml) with binaries for:

- `meraki-linux-x86_64.tar.gz` (Linux amd64)
- `meraki-macos-arm64.tar.gz` (macOS Apple Silicon)
- `meraki-macos-x86_64.tar.gz` (macOS Intel)
- `meraki-windows-x86_64.zip` (Windows amd64)

### Build from source

```bash
cargo build --release
# binary at target/release/meraki
```

## Quick Start

```bash
# Sign in (supports TOTP 2FA and --invisible)
meraki auth login

# Launch the interactive Ratatui TUI (default when no subcommand is given)
meraki

# Or use the standalone REPL
meraki repl

# Or script with JSON output
meraki overview --json
meraki assignments list --pending
```

## Auth Storage Backends

The active backend resolves in order: `--auth-store <BACKEND>` → `MERAKI_AUTH_STORE` → `config.toml` `[auth] backend` → `keyring` (default).

| Backend | Description |
| --- | --- |
| `keyring` | **Default.** Stores session JSON in the OS keyring (`service="meraki-cli"`, `user="session"`). Uses Apple Keychain, Windows Credential Manager, Linux keyutils, and pure-Rust Secret Service. |
| `encrypted-file` | Argon2id + ChaCha20-Poly1305 encrypted `session.enc` (`0600` perms). Reads `MERAKI_STORE_PASSPHRASE` or prompts interactively. |
| `plain-file` | JSON `session.json` with `0600` owner-only permissions. |
| `env` | Ephemeral session from `MERAKI_ACCESS_TOKEN` / `MERAKI_REFRESH_TOKEN` / `MERAKI_USER_ID` / `MERAKI_EMAIL`. |

Switch the persistent default anytime:

```bash
meraki config set auth.backend encrypted-file
```

## CLI Subcommands

- `meraki tui` — Interactive Ratatui TUI (default)
- `meraki repl` — Standalone line-oriented REPL
- `meraki auth {login,logout,status,refresh,mfa ...}` — Session & TOTP 2FA management
- `meraki overview` — Dashboard summary, overall grade/GPA, upcoming unsubmitted work
- `meraki classes {list,show,roster}` — Enrolled classes & rosters
- `meraki assignments {list,show,submit,draft,annotations,rubric}` — Inspect, draft locally/in cloud, attach files (`<= 25 MiB`), and turn in online work (`--editor`, `--file`, `--draft`)
- `meraki grades {list,gpa,analytics,whatif,report-cards}` — Weighted/unweighted gradebook, `standard`/`legacy` GPA, target projections, and What-If simulations
- `meraki messages {list,thread,send,read,contacts}` — Read, compose, send + notify, and mark threads read
- `meraki announcements {list,show}` — School & class announcements
- `meraki calendar {list,reminders ...}` — Shared calendar + local personal reminders
- `meraki attendance list` — Attendance history
- `meraki checkins {list,add}` — Daily mood check-ins (with automatic server-function fallback when `/rest/v1/checkins` 403s)
- `meraki portfolio {list,add,rm}` — Add and remove portfolio artifacts
- `meraki files {list,download}` — List and download signed classroom files
- `meraki quizzes {list,show,questions,submit}` — View and submit multiple-choice quizzes
- `meraki discussions {list,show}` — Discussion prompts
- `meraki record {behavior,detentions,logins,activity}` — Behavior notes, detentions, login events, and activity feed
- `meraki config {show,get,set,path}` — Read/update XDG `config.toml`

Global flags: `--json`, `--no-color`, `--auth-store <BACKEND>`, `--config <PATH>`, `-q/--quiet`.

## Interactive TUI Controls

- **Themes**: `default` (studio dark), `paper` (editorial light), `mono` (warm monochrome) — switch via `meraki config set ui.theme paper` or `:theme paper`
- **Mouse**: Click sidebar tabs, click/double-click list rows, scroll wheel over hovered pane, click modal buttons
- **Navigation**: `j`/`k`/`↑`/`↓`, `g`/`G`, `PgUp`/`PgDn`, `1`–`9`/`0`/`-` (tabs), `[`/`]`, `Tab`/`Shift+Tab`, `Enter`/`l`, `h`/`Esc`, `b` (toggle sidebar)
- **Actions**: `Ctrl+P` / `Ctrl+K` (fuzzy Command Palette), `:` (REPL command bar + drawer), `/` (live filter), `r` (refresh), `n` (context-aware new), `s` (submit/draft assignment), `Ctrl+E` (open `$EDITOR` inside Turn-in/Compose), `m` (mark thread read), `d` (delete portfolio / download file), `w` (What-If simulator), `?` (help), `q` (quit)

## License

Licensed under **AGPL-3.0-or-later**. See [LICENSE](LICENSE).
