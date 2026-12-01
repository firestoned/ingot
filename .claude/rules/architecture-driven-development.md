<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Architecture Driven Development (ADD)

> Same methodology as banlieue and mediatore: architecture is decided, recorded and
> visualized **before** code, and its security posture is re-verified **after**. The
> order is fixed:
>
> ```
> ADR  →  CALM  →  TDD  →  implement  →  docs  →  threat model
> ```

## The cycle

1. **ADR**: `docs/adr/NNNN-title.md` (lowercase-hyphen, four digits, never renumbered).
   `**Status:** … · **Date:** …` line under the title (`# NNNN: Title`), then Context /
   Decision / Consequences. One decision per ADR; a reversal marks the old one Superseded.
2. **CALM**: update `docs/architecture/calm/architecture.json`;
   `make calm-validate` must pass and `make calm-diagrams` must render before
   implementation starts. CI fails on diagram drift (`calm.yaml`).
3. **TDD**: failing test first, then the minimum implementation (`rules/testing.md`).
4. **Docs**: README status table, ADR cross-links, examples, the roadmap board.
5. **Threat model**: full pass over `docs/security/threat-model.md`, stamp bumped
   (`rules/threat-modeling.md`). **An ADR is not implemented until this pass is done.**

## When ADD applies

Full cycle for anything that changes a **trust boundary, the parameter vocabulary, a
closed primitive, an output format, the CRD API surface, what reaches user-data,
deployment topology, or a dependency on an external system** (banlieue, the Kubernetes
API, SPIRE, OpenBao, the template registry). A new parameter type, a new primitive, a
new settings-file format or a new serializer is always an ADR: each widens what customer
data can become. TDD-only for typos, isolated bugfixes and mechanical refactors. When
unsure, write the ADR.

## Checklist

- [ ] ADR written/updated, Status and Date present
- [ ] CALM updated; `make calm-validate` passes; diagrams render
- [ ] Tests written first; quality gate green (`make check`)
- [ ] README / docs / `ROADMAPS.md` row updated
- [ ] Threat-model full pass done; header stamp bumped (date + ADR range)
