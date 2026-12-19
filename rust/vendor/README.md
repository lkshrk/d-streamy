# Vendored crates

## webrtc

| | |
|---|---|
| Upstream | https://github.com/webrtc-rs/webrtc (crate `webrtc` in that workspace) |
| Version | 0.14.0 |
| Upstream commit | `a1f8f1919235d8452835852e018efd654f2f8366` (from `.cargo_vcs_info.json`) |
| Source | https://crates.io/api/v1/crates/webrtc/0.14.0/download |
| SHA-256 of the `.crate` | `08fd686c0920ac08f3a57eacc48e31f0e4ca1ffefba4478784606f78c14e83ad` (same as the `Cargo.lock` checksum it replaces) |
| License | MIT OR Apache-2.0; `LICENSE-MIT` and `LICENSE-APACHE` fetched from the upstream commit, since the published crate ships none |

Wired in through `[patch.crates-io]` and excluded from the workspace, so it is built
as a dependency only (no clippy/fmt/tests). `Cargo.toml` is the registry-normalised
manifest from the published crate. It is vendored for one patch: an RTP sender must be
able to use the SSRC Discord assigns in voice READY. See ADR 0002.

## Reference

The protocol reference is `@dank074/discord-video-stream` 6.0.0.
