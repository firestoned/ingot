<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 13: Authoring kit (C0)

**Status: not started.**

## Scope

Template spec, `quartier template lint` and `render --dry-run`, golden-test harness,
templates published as signed OCI artifacts with semver and a license field.

**Size:** M (3 to 4 weeks, one engineer working focused).

## Exit criteria

> A new template can be written, linted, tested and released without touching controller code

## Tasks

- [ ] Template spec documented: parameters, primitives, claims, readable files for the
      login accounts, state class (stateless, volume-backed or clustered), license field
- [ ] `quartier template lint`: schema, claims, locked values, license on the allow-list
- [ ] `quartier render --dry-run`: the same renderer as the controller, offline
- [ ] Golden-test harness: insta snapshots per template version, the injection corpus run
      over every parameter, one command for an author
- [ ] Publish as signed OCI artifacts with semver; the controller accepts templates only
      from an allow-listed signed registry
- [ ] A template authored and released end to end with the kit alone
- [ ] ADR for the template format and distribution; threat-model pass
- [ ] Post-quantum (`.claude/rules/post-quantum.md`): the registry link offers
      `X25519MLKEM768` first; the template signature uses ML-DSA or a hybrid if the
      signing tool offers one, otherwise it is recorded in roadmap 18's inventory

## Dependencies

Roadmap 01 and roadmap 02 (the validator and renderer the CLI runs). Feeds roadmap 06
(signed registry), roadmap 08 (images per template version) and every template roadmap
(14 to 17).

## Risks and open questions

- **Controller compromise**: a template is trusted code, so the registry and its signing
  key are part of the trust base. Mitigation: templates only from an allow-listed signed
  registry.
- Later candidates are chosen on demand. Each one needs a typed knob set, a defined set
  of readable files for the login accounts, and a stated state class (stateless,
  volume-backed or clustered).
