<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0006: Locked-down access, recovery is a rebuild

**Status:** Accepted · **Date:** 2026-11-30

## Context

Customers and operators will want to log in to a VM to read logs or check the application.
Interactive access is also how a VM stops being cattle: a fix applied by hand, a file copied in,
a root shell left open. Every privilege granted on the VM is one that a compromised login or an
escaped workload inherits.

## Decision

Access to a VM is read-mostly, short-lived and auditable, and nothing on it is a recovery tool.

1. **SSH by short-lived certificates from OpenBao.** An SSH CA mount with per-tenant roles,
   mapped from OIDC groups; certificates last minutes, not days (roadmap 10). No static keys.
2. **No root, no sudo, no SFTP, no forwarding.** Login accounts are unprivileged, with a defined
   set of readable files per template. An operator role may restart the primary through narrow
   polkit rules and cannot edit a locked file or stop a companion.
3. **No break-glass.** There is no emergency account, console password or key escrow.
4. **Recovery is a rebuild.** A VM that misbehaves is replaced (ADR-0005), not repaired.

## Consequences

- A VM that fails first boot cannot be debugged by logging in as root; its boot status is
  reported through the telemetry gateway as a condition on the `AppInstance` (roadmap 11).
- The controller's OpenBao token is limited by policy to the `ssh/roles/quartier-*` paths and their
  matching policies, so a controller bug cannot create arbitrary roles.
- Every login is in OpenBao's and sshd's audit logs, retained as compliance evidence
  (roadmap 12).
- Until roadmap 10 lands, quartier's VMs have no interactive access at all.
