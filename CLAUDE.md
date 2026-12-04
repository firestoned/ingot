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
- Post-quantum: every key exchange quartier configures offers `X25519MLKEM768` first
  (rustls on aws-lc-rs only; `ring` and `openssl-sys` banned), and every classical
  signature is in roadmap 18's inventory.

Full rules, adapted from banlieue and mediatore, live in `.claude/rules/`:

- `rules/architecture-driven-development.md`: the ADD cycle and when it applies.
- `rules/testing.md`: TDD, the quality gate (`make check`), test placement, the injection corpus, property tests, fuzzing and golden snapshots, and the controller's VM path proven on the lab cluster by hand before it merges.
- `rules/threat-modeling.md`: full pass over `docs/security/threat-model.md` after every implemented ADR; the header stamp is the deliverable.
- `rules/github-workflows.md`: Makefile-driven workflows, firestoned/github-actions composites, SHA pinning, `workflow_call`.
- `rules/no-real-infrastructure.md`: public repo; placeholders only, sweep the diff before finishing.
- `rules/post-quantum.md`: post-quantum key exchange now, post-quantum signatures as tools allow, the roadmap 18 inventory for every gap.
- Roadmaps: status board in `ROADMAPS.md`, detail docs in `.github/community/NN-name.md`
  (lowercase-hyphen, contiguous from 00; renumbering fixes every `roadmap NN` reference in
  the same commit). Update the board row in the same commit that changes an item's state.
