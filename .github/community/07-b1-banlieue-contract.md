<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 07: banlieue contract (B1)

**Status: not started.** The work lands in banlieue (`firestoned/banlieue`); this doc
tracks what quartier needs from it.

## Scope

Standalone disks with retain policy, user-data from a Secret reference, instance-id bump
to force re-provision, readable status and address, snapshot support.

**Size:** M (3 to 4 weeks, one engineer working focused).

banlieue stays generic and never learns about apps: quartier is a client of its
VirtualMachine API and nothing in banlieue names quartier.

## Exit criteria

> Quartier's A3 and A4 integration tests pass against banlieue with no Quartier-specific code in banlieue

## Tasks

- [ ] Standalone disks with a retain policy, attachable to a later VM
- [ ] User-data from a Secret reference on the VirtualMachine
- [ ] instance-id bump to force cloud-init re-provision
- [ ] Readable status and address on the VirtualMachine
- [ ] Snapshot support for a disk
- [ ] Each change through banlieue's own ADD cycle (ADR, CALM, tests) in banlieue
- [ ] A banlieue release tag carrying all of it; `banlieue-api` pinned to it here, kube's
      major moved in the same commit
- [ ] quartier's roadmap 03 and roadmap 04 integration tests green against that release

## Dependencies

None in quartier. Starts first, together with roadmap 00 and roadmap 01: the banlieue disk
work is one of the two longest-lead items. Gates roadmap 03 (A3) and roadmap 04 (A4).
On the critical path 07 → 03 → 04 → 16.

## Risks and open questions

- **banlieue disk and user-data changes slip**: blocks roadmap 03 and roadmap 04, and
  with them every stateful template. Mitigation: start B1 first, keep the contract
  minimal and generic.
- Open: does banlieue's VirtualMachine have disks that outlive the VM today, or is that
  new work?
