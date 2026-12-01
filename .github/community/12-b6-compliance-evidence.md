<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 12: Compliance evidence (B6)

**Status: not started.**

## Scope

Map controls to the existing SOX and SOC matrix, retain OpenBao and sshd audit logs,
document the rebuild as the patching control.

**Size:** S (1 to 2 weeks, one engineer working focused).

## Exit criteria

> Control owners can trace each customer-facing guarantee to evidence

## Tasks

- [ ] List every customer-facing guarantee (closed vocabulary, weekly rebuild, locked
      access, tenant separation) with the control that enforces it
- [ ] Map each to the existing SOX and SOC control matrix
- [ ] Retention for OpenBao issuance and sshd audit logs
- [ ] The weekly rebuild documented as the patching control, with the evidence it leaves
      (rollout status, image digests, SBOMs)
- [ ] Evidence pointers published in the docs, no real infrastructure named

## Dependencies

Roadmap 04 (the rebuild as patching control), roadmap 10 (audit logs) and roadmap 11
(telemetry retention).

## Risks and open questions

- The control matrix itself is internal; only the mapping's shape and the evidence
  pointers belong in this public repo (`.claude/rules/no-real-infrastructure.md`).
