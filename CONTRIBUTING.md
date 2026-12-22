# Contributing

Read [AGENTS.md](AGENTS.md) before changing code. It maps the crates, the build and debug loops, and the signing, privacy and style rules. For bug reports and questions, see [Help and contributing](README.md#help-and-contributing) in the README.

## Where changes land

Open a pull request against the `sunrise` branch.

## Plugin tests

Plugins in this repository are Rust compiled to WebAssembly (see the README's Rust plugins section); a JavaScript plugin is for your own use or for sharing as a file or link, not for a pull request here. A wasm plugin comes with tests in `crates/plugin-harness/tests/plugins/<name>.rs`, named after the plugin with `_` for `-`. They are plain Rust that never ends up in the plugin: circus starts the plugin you built, with no Discord running, and the tests do what a user would and check what the plugin did.

```rust
use plugin_harness::{Api, Message, scenario};

const DELETE: Api = Api::DeleteMessage {
   channel: 500,
   message: 900,
};

scenario!(says_when_discord_refuses, |app| {
   app.reply(DELETE, 403);
   app.action()
      .press(&Message::new(900).in_channel(500).by(app.me()));
   assert_eq!(app.toasts(), ["Delete failed: Discord returned HTTP 403"]);
});
```

Each `scenario!` runs once as every client the plugin supports (Android, Linux, macOS, Windows), on the Discord builds `web/discord.json` pins. Cover each thing the plugin offers once: a menu row gets pressed, a command gets run, an event it listens for arrives. Edge cases are up to you. Write fixtures by hand, never from a real account's messages.

For a new plugin, add its module to `main.rs` in that folder. Run the tests with `nu scripts/test-plugins.nu --linux <path to discord-phoenix>` (`--help` lists the other clients), plus a module name like `quick_delete` to run one plugin's. `quick_delete.rs` and `message_latency.rs` there are the examples to copy, and `crates/plugin-harness/src/app.rs` is what a test can do. When a test needs something `App` lacks, add it there in the same change.

Scenarios run the plugin with no real Discord. When what a plugin does only shows on a real client, add a live step too: non-obvious or intricate end-to-end behavior such as rewriting or dropping a gateway event before Discord stores it, or state that has to hold across several steps. Add one function to `crates/plugin-harness/src/live.rs` that checks the result in the client, the way `clear_urls`, `block_keywords` and `no_blocked_messages` read Discord's cache, and call it from `Live::run`. Every live step runs on every patchset on every pinned client, so add one per behavior only a real client can show, not a copy of the scenarios, and skip it for plugins whose scenarios already cover what they do.

## Before uploading

- Commit subjects read `area: lowercase imperative`, for example `runtime: add select settings`. A body is optional and explains why.
- Keep clippy clean on every target the change touches. AGENTS.md lists them.
- Cut everything the change does not need: single-use helpers, repeated literals that one function can build, tag enums or options with one value, unreachable branches, checks for states something earlier already rules out, overlapping tests, and comments that restate code. Reuse what the codebase already has instead of adding a parallel version, and never remove an API or feature to make a diff smaller.
- Test the change yourself on a real client before uploading, and say in the pull request or commit message which clients, OS versions and Discord builds you ran it on, what you checked, and which clients you did not test. This holds for changes written with an AI agent too: run what it wrote, since a clean build does not exercise the bridge, hooks or UI.
- When a change alters what anyone sees (a plugin's rows, buttons, panels or settings, a theme, a Sunrise page), add screenshots or a short recording of it on each client you tested, in the pull request description. A visual change without them is not reviewed.
- Never include tokens, message content or private account details in commits, logs or screenshots. Take screenshots on a test account, or blur chats, names and servers first.
