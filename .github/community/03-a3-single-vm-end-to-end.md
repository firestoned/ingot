<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 03: Single VM end to end (A3)

**Status: in progress.** The controller path is built (`crates/quartier-controller`,
`crates/quartier-banlieue`): template lookup, version check, validation, render, the owned
user-data Secret, the Role and RoleBinding that let banlieue's controller read it, the
owned VirtualMachine with its rendered digest (replaced by delete-then-create when the
digest, class or image changes), a TCP probe, the connection Secret and `Ready=True`,
`Serving`. kind proves it up to the VirtualMachine object, and the exit criterion was met on the
lab hypervisor on 2026-11-30 (result below). Decisions: ADR-0002 (a one-way client of
banlieue), ADR-0011 (the VM path and its RBAC).

## Scope

banlieue client, user-data as Secret reference, owner references, status conditions,
connection Secret.

**Size:** M (3 to 4 weeks, one engineer working focused).

## Exit criteria

> One AppInstance creates a working VM on the lab hypervisor and reports Ready

## Tasks

- [x] `quartier-banlieue`: typed client for banlieue's VirtualMachine API on `banlieue-api`
      pinned by release tag; kube's major moved with it
- [ ] Rendered user-data written to a Secret the VM references; the Secret owned by the
      AppInstance, never readable by customer RBAC (written and owned, `<instance>-userdata`;
      it sits in the customer's namespace, so customer RBAC on Secrets there reaches it:
      accepted risk R-9 in the threat model)
- [x] Owner references from AppInstance to VirtualMachine, Secret and connection Secret,
      so deletion cascades
- [x] Status conditions with reasons; `Ready` only once the VM serves (fail closed). One
      condition, `Ready`, whose reason says where the instance stopped (`TemplateNotFound`
      through `Serving`), with an Event on each change
- [x] Connection Secret (address, port, the template's declared client settings) for the
      customer's workloads
- [x] Re-render and re-validate on every reconcile; no cached trust in a previous render
- [x] kind suite with banlieue's VirtualMachine CRD where the VM would be
      (`make kind-e2e-reconcile`)
- [x] End-to-end run on the lab hypervisor, by hand (CI cannot reach it), 2026-11-30: the
      Ignite example reached `Serving` about 3 minutes after its VM was scheduled; a pod
      read the connection Secret and a thin client found the cluster `ACTIVE` and wrote and
      read a key; changing `heapMiB` replaced the VM (delete, then create) and it served
      again at its new address
- [x] ADR for the controller's VM path and its RBAC (ADR-0011); threat-model pass
- [ ] banlieue publishes a bridged guest's address without help (found on the lab run: the
      Cloud Hypervisor provider reads the host's ARP table; roadmap 07, B1)

## Dependencies

Roadmap 07 (B1, the banlieue contract) gates this: A3 starts as soon as B1 lands.
Roadmap 01 and roadmap 02 (validated, rendered user-data). On the critical path
07 → 03 → 04 → 16.

## Risks and open questions

- **banlieue disk and user-data changes slip**: blocks this roadmap and roadmap 04, and
  with them every stateful template. Mitigation: start B1 first, keep the contract
  minimal and generic.
- Readiness: what "the VM serves" means is per template (a health probe, roadmap 15);
  until then the generic check is conservative.
