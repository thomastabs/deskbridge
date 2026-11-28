# Contributing

DeskBridge is a side project, so expect slow replies. Issues and pull requests
are welcome.

## Build and test

```
cargo build
cargo test
cargo fmt
cargo clippy
```

CI runs on Windows, since the monitor and input code targets Windows APIs.

## Guidelines

- Keep the GUI thread non-blocking. Anything slow (DDC, network) belongs on a
  worker thread, reported back through a channel.
- Never log or persist keystrokes.
- Anything that touches the network must go through the encrypted link. Do not
  add a plaintext mode.
- Add a unit test for protocol or config changes.
- Describe what you tested on real hardware in the pull request, including the
  monitor models, since DDC/CI behavior varies a lot.

## Reporting monitor compatibility

If a monitor does or does not respond to input switching, open an issue with the
model, the cable type (HDMI or DisplayPort) and the capabilities string from the
app. That list will become a compatibility table in the docs.
