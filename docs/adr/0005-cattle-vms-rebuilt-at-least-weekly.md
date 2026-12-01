<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0005: Cattle VMs, rebuilt at least weekly

**Status:** Accepted · **Date:** 2026-11-30

## Context

A VM that is patched, tuned and repaired in place drifts from anything that can be reproduced,
and a VM that lives for months accumulates exactly the state an attacker with a foothold wants
to keep. Patching, configuration changes and template upgrades each need a mechanism; three
mechanisms are three sets of bugs.

## Decision

Every VM quartier creates is immutable and disposable.

1. **Nothing changes a running VM.** No in-place configuration push, no in-guest agent, no
   package upgrade after first boot. A VM is the output of one render of one template version.
2. **Replaced at least every 7 days.** Each VM has a maximum age, with a window and jitter so a
   fleet does not rebuild at once (roadmap 04).
3. **One operation for every change.** A configuration change, a template upgrade and the weekly
   refresh are all the same thing: render, create a new VM, wait for it to be ready, retire the
   old one. A failed replacement halts and leaves the old VM serving.
4. **State lives outside the VM.** On a retained data disk that outlives each VM (banlieue,
   roadmap 07), or outside it altogether. A template declares its state class (`Stateless`,
   `VolumeBacked`, `Clustered`) and the replacement honours it; a version upgrade of a stateful
   template takes a snapshot first.

## Consequences

- Patching is a rebuild: a fixed base image or package reaches every VM within a week without a
  separate process, and that is the patching control offered to auditors (roadmap 12).
- The replacement path runs every week for every instance, so it is the best-tested path in the
  system rather than an emergency procedure.
- Clients must tolerate an address change or a brief failover; clustered templates replace one
  member at a time under a disruption budget (roadmap 16).
- The status records the digest of the rendered user-data the current VM was built from, so a
  change in desired output is visible and drives the replacement.
