# AGENTS.md

Guidance for coding agents working on this repository. User-facing documentation is the
built-in help, `crates/taggr-tui/src/guide.txt` (`taggr --help`) and
`crates/taggr-cli/src/help.txt` (`taggr-cli --help`), plus `README.md`; keep them consistent
with behaviour.

## What this is

`taggr-tui`: a terminal client for [Taggr](../taggr) in Rust (edition 2024), a sibling of
`../mailbox` and `../organiser` with the same look and conventions. A ratatui TUI, plus
`taggr-cli`, a non-interactive client for coding agents (`crates/taggr-cli/src/help.txt`).
It talks to the Taggr canister on the Internet Computer through `ic-agent` and aims to cover
everything the web app (`../taggr/src/frontend/src`) does that a delegated session may do.

Sign-in is a delegation: the client makes a random session key and shows the web app's
`#/delegate/<domain>/<principal>` link (the custom-domain flow); the user authorises it in the
browser and the backend resolves the session to their account for 4 weeks
(`crates/taggr-core/src/identity.rs`).
Methods the backend gates with `raw_caller` (tips, proposals and votes, `set_bucket`,
`create_user`, principal change, `crypt`, cold wallet) reject sessions, and ledger and
management-canister calls would run as the session key: none of that is in either client.
Check `../taggr/src/backend/updates.rs` before adding a write: it must use `caller`.

## Commands

```sh
cargo build                 # debug binaries: ./target/debug/taggr, ./target/debug/taggr-cli
cargo test                  # unit tests (markdown, drafts, patches, session key, sign-in link, CLI)
cargo clippy                # keep it clean
cargo fmt
nix build .#taggr-tui .#taggr-cli   # packages; only when touching nix/ or dependencies
./target/debug/taggr --help
./target/debug/taggr-cli --help
```

The CLI's sandbox: `TAGGR_CLI_CONFIG=$S/cfg.toml TAGGR_CLI_SESSION=$S/cli-session`. Its write
commands take `--dry-run`; on mainnet use nothing else.

Do **not** run `nix profile install`, push, or touch the user's real `~/.config/taggr-tui`,
`~/.local/share/taggr-tui/session` or `~/.cache/taggr-tui`. Do not commit unless asked.
Never authorise a session for a real account or call update methods on mainnet: they cost
credits and publish content. Write paths are tested against a local replica only.

## Releases

`.github/workflows/ci.yml` checks fmt, clippy, tests and the flake on every push. Each binary
is released on its own: a push to `main` whose `crates/taggr-tui/Cargo.toml` version has no
release yet publishes `v<version>` (marked latest), one whose `crates/taggr-cli/Cargo.toml`
version has none publishes `cli-v<version>`. Each holds static musl binaries for Linux
x86_64/aarch64 and macOS binaries for aarch64/x86_64, with `.sha256` files. To release a
binary, bump its crate's version; `taggr-core` has no releases, so a core change ships when
the binaries that need it are bumped. `install.sh` downloads the latest TUI release, or with
`--cli` the latest CLI one (or uses the flake on NixOS: `#taggr-tui`, `#taggr-cli`); keep its
asset names and tag prefixes in step with the workflow.

## Running safely

Read-only browsing of mainnet is anonymous and harmless. Sandbox every run so real files
stay untouched:

```sh
S=$(mktemp -d)
tmux -L uitest new -d -s t -x 140 -y 45 \
  "env XDG_CACHE_HOME=$S/cache XDG_CONFIG_HOME=$S/cfg TAGGR_TUI_SESSION=$S/id ./target/debug/taggr"
sleep 4; tmux -L uitest capture-pane -p -t t      # add -e to see colours
tmux -L uitest send -t t j Enter                   # keys; sleep between Esc and letters
tmux -L uitest kill-server
```

On this machine `tmux` may be a shell alias; call `/usr/bin/tmux`. For a local replica set
`url` (anything that is not a mainnet boundary node) and `canister` in a sandbox
`$S/cfg/taggr-tui/config.toml`.

## Layout

A Cargo workspace: `crates/taggr-core` (library, never released) holds what the clients
share; `crates/taggr-tui` is the TUI, `crates/taggr-cli` the agent CLI.

| File | Responsibility |
|---|---|
| `crates/taggr-tui/src/main.rs` | entry point of binary `taggr`: `--help` prints `guide.txt`, otherwise loads config and runs the TUI |
| `crates/taggr-tui/src/guide.txt` | the help text: sign-in, config reference, keys, post format |
| `crates/taggr-tui/src/config.rs` | `config.toml` (`TAGGR_TUI_CONFIG` overrides), session key and cache paths |
| `crates/taggr-core/src/identity.rs` | random session key, key file (0600), delegation domain and sign-in link |
| `crates/taggr-core/src/ic.rs` | `ic-agent` wrapper: Taggr's raw JSON methods, Candid calls |
| `crates/taggr-core/src/api.rs` | typed models and one method per canister/ledger call |
| `crates/taggr-core/src/posts.rs` | edit patches (diff-match-patch), versions, freeing pictures |
| `crates/taggr-tui/src/pgp.rs` | PGP via the user's `gpg`: armored blocks in posts, decrypt, encrypt |
| `crates/taggr-tui/src/markdown.rs` | Markdown → styled lines; `@user #tag $TOKEN /REALM`, `/blob/` pictures, cut |
| `crates/taggr-tui/src/tui/mod.rs` | `App`: background calls, sidebar, page stack, popups, sign-in polling, event loop |
| `crates/taggr-tui/src/tui/page.rs` | `Page`, `Kind`, `Target`, entries and selection; what each page loads |
| `crates/taggr-tui/src/tui/view.rs` | how each page kind turns into entries |
| `crates/taggr-tui/src/tui/actions.rs` | keys on pages and every action/form (react, wallet, settings, realms…) |
| `crates/taggr-tui/src/tui/compose.rs` | posts in $EDITOR: templates, headers, picture upload |
| `crates/taggr-tui/src/tui/form.rs` | form popups (text, yes/no, choice, long text via $EDITOR) |
| `crates/taggr-tui/src/tui/images.rs` | picture fetching, disk cache, graphics protocol choice |
| `crates/taggr-tui/src/tui/draw.rs` | all rendering; theme in `page.rs` constants |
| `crates/taggr-cli/src/main.rs` | CLI: argument parsing, commands, login polling, exit codes |
| `crates/taggr-cli/src/out.rs` | CLI output: one view per object (post, notification, user, realm, hit), text and JSON |
| `crates/taggr-cli/src/help.txt` | the CLI help, written for agents: commands, output format, exit codes |
| `nix/`, `flake.nix` | package, Home Manager module (`programs.taggr-tui.settings` → config.toml) |

## Model

- **Calls**: `App::bg(fut, then)` runs a future on the tokio runtime and hands its value to
  `then` on the UI thread (via `App::tx`); errors go to the status line and stop page
  spinners. `App::act` is the same for updates: status message, then reload page and user.
- **Pages**: `App::pages` is a stack; the sidebar replaces it, Enter pushes, Esc pops. Each
  `Page` has a unique `id`; loads find their page by it, so late replies never land on
  another page. `view::build` turns a page into `Entry`s (lines + optional `Target`) for the
  current width; `Page::dirty` forces a rebuild, `sel_key` keeps the selection across rebuilds.
- **Selection**: only entries with a target are selectable; ↑/↓ (j/k) always move to the
  previous/next one, Space/PgUp/PgDn scroll. Only Enter opens; ←/h/Esc go back. Loads that
  reset a page (tab switch) must not leave `sel_key` on the "load more" row; "load more"
  selects the first new post.
- **Layout helpers** (`page::Out`): consecutive `kv` pairs become a multi-column grid,
  `users` flows names inline, `table` aligns columns, `actions` is a row of ▸ actions (Enter:
  menu), `tab_bar` records click ranges, `boxed` frames reposts, polls and reports; comments
  hang off `│` guides. Feed posts and the open post are framed cards (`page::post_card`,
  `frame_style`); `draw` lights the selected frame up. Keep screens dense: no one-item-per-line lists. The bottom line
  (`draw::hints`) lists the keys for the selected target.
- **Backend shapes**: JSON methods take `null`, a value, or an array of arguments
  (`ic::encode_args`); updates reply `{"Ok": …}`/`{"Err": …}` (`Api::call`), a few toggles
  reply bare values (`Api::call_any`). `add_post`, `edit_post`, ledgers and buckets are
  Candid. Source of truth: `../taggr/src/backend/{queries,updates}.rs`.
- **Posts**: `compose::Draft` writes a template to `~/.cache/taggr-tui/drafts`; top-level
  posts have header lines (`Realm:`, polls `Deadline:`/`Option:`). Local `![](path)`
  pictures are uploaded to the user's bucket on posting. Edits send a diff-match-patch patch
  from the new body back to the old one (as the web app does).
- **Pictures**: collapsed to one line by default (`I` per post, `expand_images` config). No
  terminal capability query (it swallows the first key when a terminal does not answer); the
  protocol comes from the environment or `image_protocol`, half blocks in tmux.
- **Icons**: Nerd Font glyphs by default via `page::ic(app, nerd, plain)`; always give a plain
  fallback for `icons = "plain"`. Emoji variation selectors and joiners are stripped
  (`markdown::render`, `draw::plain_width`): terminals disagree on their width.
- **Sign-in**: `identity::load_or_create` keeps one session key per client; the link names
  the configured domain if the backend lists it, else `localhost` (every canister adds it on
  init), else the first listed one (`delegation_domain`). The TUI's `Kind::SignIn` page polls
  `user(null)` every 3 s (`SIGN_IN_POLL`) until it resolves; a stored key that resolves to no
  user (unauthorised or expired) opens that page at start. Pictures upload only if the user
  has a bucket and authorised the session after creating it (the web app adds the session to
  the bucket on Authorise).
- **CLI**: `out.rs` has one serialisable view per object; JSON is the view, text is its
  `text()` (header line, body indented two spaces), so both stay in step. Every command
  prints one value (`Ctx::emit`); `login` may print two (link, then signed in) as JSON lines.
  Errors: `Usage` exits 2, `SignedOut` 3, anything else 1. Writes build their arguments,
  return early on `--dry-run` (with the cost where it is known), then check `Ctx::me` before
  calling. Bodies come from `--body-file` or stdin. New commands go in `help.txt` too.
- British English in user-facing text, like the web app.
