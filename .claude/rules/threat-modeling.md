<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Threat Modeling

> `docs/security/threat-model.md` is a living document and the **last step of the ADD
> cycle**. After implementing any ADR, walk **every** section (components, assets,
> actors, trust boundaries including the Mermaid diagram, STRIDE tables, hardening,
> accepted risks), not just the table that obviously changed.

## Requirements for a pass

1. Every new or changed threat maps to a **control that exists** in `crates/` or
   `deploy/`, cited by file, or it is an entry in the Accepted risks section with an
   explicit *Revisit when*, or a finding to fix before the ADR counts as implemented.
   Never write a control that does not exist yet as though it does.
2. Classify with STRIDE, per trust boundary, in the existing table format.
3. Update the Mermaid trust-boundary diagram when components or boundaries change.
4. **Bump the header stamp**: date *and* ADR range
   (`Last full pass YYYY-MM-DD, against ADR-0001 … ADR-NNNN`). An unchanged stamp
   means the pass did not happen. "No change" is a valid conclusion, but it is still
   a pass: bump the stamp and say so.
5. Never record a specific unremediated vulnerability here: this file is public.
   Findings go through GitHub private vulnerability reporting (see `SECURITY.md`).
6. No real infrastructure identifiers (`rules/no-real-infrastructure.md`).

## The boundaries quartier always has

The pass walks these every time, whatever the ADR was about:

- **Customer to controller**: an AppInstance is untrusted data. Every value is checked
  against its template's schema at admission (the generated CEL policy) and again in
  the controller, and reaches output only through a typed serializer.
- **Template author to controller**: an AppTemplate is trusted, versioned code, taken
  only from the allow-listed signed registry.
- **Controller to banlieue and the Kubernetes API**: what the controller's RBAC lets it
  create, and what a customer's RBAC does not (VirtualMachines, other tenants'
  instances, the user-data Secrets).
- **Controller to guest**: user-data is root code on first boot. Anything new that
  reaches it is the highest-risk change in this repo.
- **Inside the guest**: the login accounts (observer, operator), locked files,
  companions, local privilege escalation.
- **Controller to SPIRE and OpenBao** (roadmaps 09 and 10): the bootstrap token, the
  controller's OpenBao policy limited to `ssh/roles/quartier-*`.

## Trigger questions

Any **yes** means that section changes: new binary, crate, CRD field or primitive? New
parameter type or output format? New credential, token or key (bootstrap token, OpenBao
token, SSH CA)? New identity (SPIFFE ID, ServiceAccount, OpenBao role)? New call to an
external system? Customer data crossing a boundary it did not before? A weakened or
invalidated accepted risk?

## Scope

Full pass for any implemented ADR. Not required for TDD-only changes, but a "trivial"
fix that changes who can reach what, or what a customer value can become, was not
trivial: write the ADR, then do the pass.
