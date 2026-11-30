<!-- Copyright (c) 2026 Erick Bourgeois, ingot -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0002: ingot is a separate project and a one-way client of banlieue

**Status:** Accepted · **Date:** 2026-11-30

## Context

banlieue schedules and runs VMs on several hypervisors behind one Kubernetes API. Its value is
that it is generic: a `VirtualMachine` boots an image with the user-data it is given, and
banlieue has no idea what runs inside. ingot needs application knowledge (parameter schemas,
renderers per workload, probes, connection details) and a dependency tree of its own (a YAML
serializer, an XML writer, later OpenBao and OCI clients). Putting either into banlieue would
widen banlieue's scope and its supply chain for every user that never runs an application.

## Decision

ingot lives in its own repository and is a client of banlieue's `VirtualMachine` API, never the
other way round.

1. ingot consumes banlieue's CRD types as the `banlieue-api` crate, pinned to a release tag
   (`Cargo.toml`; `deny.toml` allows that one git source).
2. Only `ingot-banlieue` knows banlieue's types. The rest of the workspace talks to it through
   ingot's own types, so a banlieue API change is absorbed in one crate.
3. What ingot needs from banlieue is a minimal, generic contract delivered in banlieue
   (roadmap 07): standalone disks with a retain policy, user-data from a Secret reference, an
   instance-id bump to force re-provisioning, a readable status and address, and snapshots.
   Nothing in that contract names an application, and banlieue never imports ingot.

## Consequences

- banlieue keeps its scope and assurance level; ingot carries its own.
- Schema drift between the two is caught at compile time by the pin, not at runtime.
- A banlieue release ingot needs is a dependency bump and a change in one crate.
- ingot cannot shortcut banlieue: anything it needs from a VM goes through banlieue's public API,
  which keeps the contract honest for other clients.
