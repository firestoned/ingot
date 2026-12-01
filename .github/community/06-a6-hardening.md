<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 06: Hardening (A6)

**Status: not started.**

## Scope

Metrics, events, CRD versioning and conversion, RBAC split between platform and
customers, docs.

**Size:** M (3 to 4 weeks, one engineer working focused).

## Exit criteria

> Upgrade from the previous CRD version works in place, customer RBAC cannot touch VirtualMachines

## Tasks

- [ ] Controller metrics and traces (tracing and OpenTelemetry): reconcile latency,
      rollout state, validation failures by reason; never values or user-data
- [ ] Kubernetes Events on every condition change
- [ ] CRD versioning: a second version, conversion between them, storage version
      migration; an in-place upgrade from the previous version tested in kind
- [ ] RBAC split: platform roles (AppTemplate, VirtualMachine, Secrets) and customer roles
      (AppInstance in their namespace only); a kind test proves customer RBAC cannot get,
      list, create or patch VirtualMachines or user-data Secrets
- [ ] Templates only from an allow-listed signed registry (with roadmap 13)
- [ ] Operator and author docs on the published site
- [ ] Supply-chain gates complete: CycloneDX SBOM per release, signed release artifacts
- [ ] ADR for the RBAC split and versioning; threat-model pass

## Dependencies

Roadmap 03, roadmap 04 and roadmap 05 (what is hardened). Roadmap 13 for signed template
distribution.

## Risks and open questions

- **Controller compromise**: it can create VMs and OpenBao roles. Mitigation:
  least-privilege tokens limited by policy, RBAC split, templates only from an
  allow-listed signed registry.
