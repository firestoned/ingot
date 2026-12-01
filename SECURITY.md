<!--
Copyright (c) 2026 Erick Bourgeois, quartier
SPDX-License-Identifier: Apache-2.0
-->
# Security Policy

## Supported Versions

quartier is pre-1.0 and under active development. Only the latest commit on
`main` and the most recent release receive security fixes.

| Version | Supported |
| ------- | --------- |
| latest release / `main` | ✅ |
| anything older | ❌ |

## Reporting a Vulnerability

Use GitHub [private vulnerability reporting](https://github.com/firestoned/quartier/security/advisories/new).
Do not open a public issue for a security finding, and do not record specific
unremediated findings in the public [threat model](docs/security/threat-model.md).

You can expect an acknowledgement within a week. Please include the commit or
release you tested, the component (the validator in `quartier-schema`, the renderer in
`quartier-render`, the admission policy, the controller, the `quartier` CLI, a template),
and a reproduction. For a renderer or validator finding, the AppTemplate and the
AppInstance values that trigger it are the reproduction.

## What is in scope

Anything that lets a customer value reach rendered output as code or configuration
outside its slot (a value that escapes into a shell line, a cloud-config directive, a
file, a unit or a settings element it was not declared for); anything that lets a
customer create, change or read VirtualMachines, their disks or user-data, or another
tenant's AppInstance; anything that lets a login account inside the guest (observer or
operator) escalate, edit a locked file, stop a companion or open SFTP or forwarding;
and anything that lets the controller's credentials (its Kubernetes RBAC, its OpenBao
token) be used beyond the policy that bounds them.
