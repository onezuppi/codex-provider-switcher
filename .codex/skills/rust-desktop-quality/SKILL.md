---
name: rust-desktop-quality
description: Maintain the Rust Windows tray switcher, including Win32 event handling, Codex provider changes and LiteLLM data. Use for Rust implementation, refactors and reviews in this project.
---

Keep each hand-written Rust file at or below 200 lines after rustfmt. Split by responsibility or platform interface. The crate build script enforces the limit.

- Keep app-server transport, config writes, process control, SQLite reads and LiteLLM HTTP separate. Use concrete interfaces; introduce a trait only when implementations actually need to vary.
- Keep network and subprocess work off the UI thread. Send results back as messages, then render the snapshot on the UI thread.
- Keep Win32 and SQLite unsafe code at their adapters. Make pointer lifetimes and ownership explicit. Keep a window callback registered only while its state is alive, and restore it before freeing state.
- Keep provider changes cancellable until closing or writing starts. Preserve read-only checks for active chats and versioned config writes. Validate the LiteLLM catalog before closing Codex.
- Prefer the Rust standard library and existing dependencies. Consult the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) and [Rustonomicon FFI chapter](https://doc.rust-lang.org/nomicon/ffi.html) for foreign interface changes.
- Use cargo fmt, a release build, and Clippy with warnings as errors. When UI verification is requested, verify tray registration, open the panel and dismiss it before claiming the flow works.
