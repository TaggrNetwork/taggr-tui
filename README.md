# taggr-tui

Terminal clients for [Taggr](https://taggr.link), the decentralised social network on the
Internet Computer:

- **taggr** (package `taggr-tui`), a full-screen client: feeds, realms, profiles, threads, inbox, posting in
  `$EDITOR`, reactions, polls, PGP, wallet balances and more.
- **taggr-cli**, a non-interactive client for coding agents: compact text or JSON output,
  `--dry-run` for every write, distinct exit codes.

## Install

Linux and macOS, x86_64 and aarch64:

```sh
curl -fsSL https://raw.githubusercontent.com/TaggrNetwork/taggr-tui/main/install.sh | sh              # taggr-tui
curl -fsSL https://raw.githubusercontent.com/TaggrNetwork/taggr-tui/main/install.sh | sh -s -- --cli  # taggr-cli
```

Binaries go to `~/.local/bin`; set `TAGGR_TUI_INSTALL_DIR` to install elsewhere. On NixOS
the script installs the flake instead, or do it by hand:

```sh
nix profile add --no-write-lock-file github:TaggrNetwork/taggr-tui#taggr-tui   # or #taggr-cli
```

The flake also has a Home Manager module, `homeManagerModules.default`, which writes
`programs.taggr-tui.settings` to `config.toml`. From source:

```sh
cargo install --git https://github.com/TaggrNetwork/taggr-tui --locked taggr-tui   # or taggr-cli
```

## Sign-in

Browsing works without signing in. To post, both clients make a session key and show a link
to the Taggr web app: open it in a browser where you are signed in (any method) and choose
**Authorise**. The session then acts as your account for 4 weeks. Your own key never leaves
the browser.

Taggr doesn't let sessions tip, send tokens, vote on proposals or manage storage; use the web
app for those.

## Usage

```sh
taggr                # start; taggr --help: keys, configuration, post format
taggr-cli --help     # commands, output format, exit codes
taggr-cli login      # prints the link, waits for the authorisation
taggr-cli inbox
echo "Hello, Taggr" | taggr-cli new --realm DAO --dry-run
```

## Development

A Cargo workspace: `crates/taggr-core` (shared library), `crates/taggr-tui`,
`crates/taggr-cli`. `cargo build`, `cargo test`, `cargo clippy`. Each binary is released on
its own when its crate version changes (`v*` for the TUI, `cli-v*` for the CLI). See
[AGENTS.md](AGENTS.md) for the architecture and how to run it safely.
