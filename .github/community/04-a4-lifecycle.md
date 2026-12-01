<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 04: Lifecycle (A4)

**Status: not started.** Decisions: ADR-0005 (cattle VMs rebuilt at least weekly).

## Scope

Ordinal replicas, rolling and surge replace, readiness gating, maxAge with window and
jitter, retained data disks, snapshot before version upgrade.

**Size:** L (6 weeks or more, one engineer working focused).

Config changes, template upgrades and the weekly refresh are the same operation: a
replacement.

## Exit criteria

> A weekly rebuild and a config change both complete with data intact, a failed replacement halts and leaves the old VM serving

## Tasks

- [ ] Ordinal replicas with stable names (`<instance>-0`, `-1`, ...)
- [ ] Rolling replace (one ordinal at a time) and surge replace (new before old)
- [ ] Readiness gating: the next ordinal waits for the replacement to serve; a
      replacement that never becomes ready halts the rollout and leaves the old VM serving
- [ ] `maxAge` (at most 7 days) with a rebuild window and jitter, so a fleet does not
      rebuild at once
- [ ] Retained data disks: detached from the old VM, attached to the new one, never
      deleted by a replacement
- [ ] Snapshot before a template version upgrade; restore path documented
- [ ] instance-id bump to force re-provision when only user-data changed
- [ ] Status shows the rollout: current and target versions per ordinal, the halt reason
- [ ] kind suite with the fake banlieue; lab hypervisor run of a rebuild and a config
      change with data intact, by hand, stated in the PR
- [ ] ADR for replacement semantics and disk retention; threat-model pass

## Dependencies

Roadmap 03 (a single VM end to end) and roadmap 07 (B1: standalone disks with a retain
policy, instance-id bump, snapshot support). Roadmap 08 (B2) makes the weekly rebuild
pick up a patched base image. On the critical path 07 → 03 → 04 → 16.

## Risks and open questions

- **banlieue disk and user-data changes slip**: blocks this roadmap. Mitigation: start
  B1 first, keep the contract minimal and generic.
- **Ignite rebuild causes data loss or rebalance storms**: the replacement semantics
  here are what roadmap 15 and roadmap 16 rely on. Mitigation: one node at a time,
  snapshot before version upgrades.
- Open: does banlieue's VirtualMachine have disks that outlive the VM today, or is that
  new work?
- Open: are rebuild windows chosen by customers within bounds, or assigned by the
  platform?
