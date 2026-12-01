<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 17: GridGain (C4)

**Status: not started.**

## Scope

Same shape as C2 and C3 for the edition confirmed in the licensing review.

**Size:** M (3 to 4 weeks, one engineer working focused).

GridGain Community is Apache-based, but features in the commercial editions are
license-key gated. The review should settle the exact edition and version before any
image is built.

## Exit criteria

> Licensing review recorded in the template, tests mirror Ignite's

## Tasks

- [ ] Licensing review: edition, version, license terms, whether any feature needs a key;
      recorded in the template's license field and an ADR
- [ ] Template mirroring roadmap 15 and roadmap 16 (single node and clustered)
- [ ] Tests mirroring Ignite's: golden snapshots, corpus, lab runs
- [ ] Image through the pipeline (roadmap 08), only after the review

## Dependencies

Roadmap 15 and roadmap 16 (the shape it mirrors), roadmap 08 (the image) and roadmap 13
(the license field).

## Risks and open questions

- **GridGain edition and license unclear**: rework or a license problem after images
  exist. Mitigation: licensing review before C4.
