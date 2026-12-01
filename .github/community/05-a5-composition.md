<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 05: Composition (A5)

**Status: not started.**

## Scope

Primary plus companions, systemd resource slices, summed sizing, claim conflicts at
admission.

**Size:** M (3 to 4 weeks, one engineer working focused).

One VM runs a primary workload and any number of companions (OTEL first), composed from
declared claims with conflict checks.

## Exit criteria

> A primary and one companion run together, a colliding port or path is rejected with a clear message

## Tasks

- [ ] `AppInstance` names one primary template and zero or more companion templates,
      each with its own validated values
- [ ] Composition in `quartier-render`: the union of every template's primitives, each in
      its own systemd slice with the template's declared CPU and memory bounds
- [ ] Summed sizing: the VM's size is the sum of the primary's and companions'
      requests, bounded by the template's limits
- [ ] Claim conflicts (ports, paths, units, users) checked in the renderer and at
      admission, with a message naming both claimants
- [ ] A companion cannot read or write the primary's locked files, and the reverse
- [ ] Golden snapshots for a primary plus one companion; corpus run over the composition
- [ ] kind suite; lab hypervisor run of a primary and one companion, by hand
- [ ] ADR for composition and slices; threat-model pass

## Dependencies

Roadmap 02 (claims and conflict checks), roadmap 01 (admission), roadmap 03 (a VM to
compose into). Roadmap 14 (C1, the OTEL host agent) is the first real companion.

## Risks and open questions

- Admission-time conflict checks across templates need the templates' claims at
  admission; the generated policy must carry them or the check moves to a webhook, which
  is a new trust boundary (ADR).
