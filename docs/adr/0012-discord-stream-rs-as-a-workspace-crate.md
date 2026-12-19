# 0012 — Keep discord-stream-rs as a workspace crate, not a vendored one

Status: accepted (2026-12-19)

## Context

The Discord voice and Go Live transport started as the published crate `discord-stream-rs` 0.1.3 by Tky567, vendored under `rust/vendor/discord-stream-rs` (ADR 0001). Upstream has published nothing since 2026-04-18 and its repository is gone, while the fork has taken dozens of changes: the DAVE rework, the routing-path endpoint fix, the aws-lc-rs switch.

Being labelled vendored had costs. Renovate's `config:recommended` ignores `**/vendor/**`, so the crate's dependencies were never updated and drifted from the rest of the workspace (`tokio-tungstenite` 0.24 beside 0.30). It did not inherit the workspace lints.

## Decision

Move the crate to `rust/crates/discord-stream-rs` as a regular workspace crate: workspace edition, lints and `publish = false`, updated by Renovate like any other crate. It keeps its name, its own version (`0.1.3+dstreamy`) and its MIT licence with the original copyright; `PROVENANCE.md` records the import and its changes since.

## Consequences

- Renovate opens updates for the crate's dependencies, and CI lints it like our own code.
- `scripts/third-party-notices.py` still credits Tky567's MIT licence, now pointing at `PROVENANCE.md`.
- `rust/vendor/` holds only the patched `webrtc` (ADR 0002).

## Rejected

- Publishing it as a crate of its own: it builds on the patched `webrtc`, which `[patch.crates-io]` cannot carry to other projects, and d-streamy is its only user.
- A separate repository: most transport changes also touch `dstreamy-discord` or the mock, so each would become two PRs and a release.
