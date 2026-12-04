<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 10: OpenBao SSH (B4)

**Status: not started.** Decisions: ADR-0006 (locked-down access, recovery is a
rebuild).

## Scope

SSH CA mount, per-tenant roles and policies, OIDC group mapping, sshd hardening,
principals files, polkit rules for operator, audit trail.

**Size:** L (6 weeks or more, one engineer working focused).

SSH uses short-lived certificates from OpenBao. No root, no sudo, no SFTP, no
break-glass. Recovery is a rebuild.

## Exit criteria

> An observer and an operator can log in with 30 minute certificates, neither can edit a locked file or stop a companion, no SFTP or forwarding works

## Tasks

- [ ] OpenBao SSH CA mount and its trust in the image (`TrustedUserCAKeys`)
- [ ] Per-tenant roles and policies created by the controller under `ssh/roles/quartier-*`
      only; the controller's OpenBao token is limited by policy to those paths and their
      matching policies, so a controller bug cannot create arbitrary roles
- [ ] OIDC group mapping to the observer and operator roles
- [ ] 30 minute certificates; principals files per account
- [ ] sshd hardening: no root login, no SFTP subsystem, no agent, TCP or X11 forwarding,
      no tunnels
- [ ] polkit rules: the operator may restart the primary's units only, never stop a
      companion; no sudo anywhere
- [ ] Locked files are not writable by either account (ownership, mode, read-only mounts)
- [ ] Audit trail: OpenBao issuance and sshd logins retained (roadmap 12)
- [ ] Never log OpenBao tokens; the controller's token is read from a Secret at runtime
- [ ] Lab hypervisor run proving the exit criteria, by hand
- [ ] ADR; threat-model pass
- [ ] Post-quantum (`.claude/rules/post-quantum.md`): sshd keeps the hybrid KEX
      `mlkem768x25519-sha256` (no classical-only `KexAlgorithms`), tested in the image;
      the SSH CA's and certificates' signature algorithm recorded in roadmap 18's inventory

## Dependencies

Roadmap 03 (VMs to log in to) and roadmap 08 (sshd hardening, principals files and
polkit rules baked into the image). Feeds roadmap 12 (audit logs as evidence).

## Risks and open questions

- **Controller compromise**: it can create VMs and OpenBao roles. Mitigation:
  least-privilege tokens limited by policy, RBAC split, templates only from an
  allow-listed signed registry.
- **Local privilege escalation in the guest**: the accounts here are the starting point
  of any escalation. Mitigation: minimal image, noexec mounts, user namespaces off,
  weekly rebuild, fast patch cadence.
- Open: one OpenBao SSH CA per environment or per tenant?
