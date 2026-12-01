<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Working on quartier

- Read `docs/adr` first. A change to a trust boundary, the parameter vocabulary, a closed
  primitive, an output format or what reaches user-data starts with an ADR
  (ADR → CALM → TDD), not with code.
- Quality gate before any commit: `make check` (`cargo fmt --all -- --check`, clippy with `-D warnings`, `cargo test --workspace`, `cargo deny check`).
- No em-dashes in prose or comments.
- Closed vocabulary: customers never supply cloud-config, scripts or raw files. An
  AppInstance is untrusted data, validated against its template's schema by the controller
  on every reconcile, and at admission once the generated CEL policy is installed (roadmap
  01); a settings upload (not built yet) is parsed, allow-listed and re-serialized.
- No string-template engine. Every output format (cloud-config, XML, collector YAML) is
  built from typed data and serialized, so escaping is the serializer's job.
- `quartier-schema` and `quartier-render` are pure: no I/O, no clock, no network, and
  `#![forbid(unsafe_code)]`.
- Never log user-data, customer values or OpenBao tokens. Log instance names, template
  versions, VM names, condition reasons.
- Fail closed: an unimplemented path returns an error, never a permissive default. An
  instance never reports `Ready` before its VM serves.
- Licenses: permissive or foundation-governed only; `cargo deny` enforces the allowlist.
- Roadmaps: `ROADMAPS.md` and `.github/community/NN-name.md` (lowercase-hyphen,
  contiguous from 00). Rules in `.claude/rules/`.
