<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Never Commit Real Infrastructure Identifiers

> quartier is a public OSS repository. Never write a real hostname, IP address,
> username, tenant name, account identifier, vCenter or datastore name, or registry
> from the maintainer's (or any real) environment into a tracked file: code, tests,
> docs, ADRs, roadmaps, examples, golden snapshots, configs, comments, commit messages.
> A later commit removing it does not un-publish it.

Placeholders to use:

| Kind | Use |
| --- | --- |
| Hostname / domain | `*.home.example`, `bar.foo.io`, `example.com` (RFC 2606) |
| Documentation IPv4 | `192.0.2.x`, `198.51.100.x`, `203.0.113.x` (RFC 5737) |
| Loopback in dev configs | `127.0.0.1` is fine |
| Trust domain | `quartier.home.example`, `quartier.test` |
| Tenant / namespace | `tenant-a`, `tenant-b` |
| banlieue provider / host | `lab-kvm`, `hv-01.home.example` |
| OpenBao address / mount | `https://openbao.home.example:8200`, `ssh-quartier` |
| OIDC issuer / client id | `https://idp.example.com`, `<client id>` |
| Registry | `registry.internal:5000`, `ghcr.io/firestoned/quartier` |
| Login | `octocat`, `hexley` |

"The lab cluster" and "the lab hypervisor" are the names to use in prose for the
maintainer's environment, never its real host names.

Real values come from the environment at runtime (config files, env vars, Secrets),
never as defaults. Before finishing any task, sweep the diff:

```sh
git diff --cached -U0 | rg -i 'jeb\.ca|\brbc\b|rbc-|rbc\.|\b(?:\d{1,3}\.){3}\d{1,3}\b' | rg -v '127\.0\.0\.1|0\.0\.0\.0|192\.0\.2\.|198\.51\.100\.|203\.0\.113\.'
```
