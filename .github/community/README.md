<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Roadmap detail docs

Reading order matches the numeric prefix: contiguous from `00`, two digits,
lowercase-hyphen names, renumbered as a whole run when one is inserted or
retired (fix every `roadmap NN` reference in the same commit). The status
board is [`ROADMAPS.md`](../../ROADMAPS.md) at the repo root. Each doc also
carries its milestone ID (A0 to A6 for the core controller, B1 to B6 for
platform integration, C0 to C4 for the template catalog, D0 for cross-cutting work).

| # | Milestone | Doc | One line |
| --- | --- | --- | --- |
| 00 | A0 | [00-a0-foundations.md](00-a0-foundations.md) | Workspace, CRD types and their generator, controller skeleton, kind tier, CI |
| 01 | A1 | [01-a1-schema-and-validation.md](01-a1-schema-and-validation.md) | Typed template parameters, the validator, the generated CEL admission policy |
| 02 | A2 | [02-a2-renderer.md](02-a2-renderer.md) | Closed primitives, cloud-config from typed data, claims, settings ingest, the injection corpus |
| 03 | A3 | [03-a3-single-vm-end-to-end.md](03-a3-single-vm-end-to-end.md) | One AppInstance to one working VM through banlieue, `Ready` only when it serves |
| 04 | A4 | [04-a4-lifecycle.md](04-a4-lifecycle.md) | Replicas, rolling and surge replace, maxAge, retained disks, snapshots |
| 05 | A5 | [05-a5-composition.md](05-a5-composition.md) | Primary plus companions in systemd slices, claim conflicts at admission |
| 06 | A6 | [06-a6-hardening.md](06-a6-hardening.md) | Metrics, events, CRD versioning and conversion, the platform and customer RBAC split |
| 07 | B1 | [07-b1-banlieue-contract.md](07-b1-banlieue-contract.md) | What quartier needs from banlieue: retained disks, user-data from a Secret, snapshots |
| 08 | B2 | [08-b2-image-pipeline.md](08-b2-image-pipeline.md) | One signed, digest-pinned image per template version via Kairos |
| 09 | B3 | [09-b3-workload-identity.md](09-b3-workload-identity.md) | A SPIRE identity per VM with no secret in user-data |
| 10 | B4 | [10-b4-openbao-ssh.md](10-b4-openbao-ssh.md) | 30 minute SSH certificates from OpenBao, no root, no sudo, no SFTP |
| 11 | B5 | [11-b5-observability-gateway.md](11-b5-observability-gateway.md) | OTEL gateway stamping tenant and VM from the credential, boot status as conditions |
| 12 | B6 | [12-b6-compliance-evidence.md](12-b6-compliance-evidence.md) | Each customer-facing guarantee traced to evidence |
| 13 | C0 | [13-c0-authoring-kit.md](13-c0-authoring-kit.md) | Template spec, lint, dry-run render, golden harness, signed OCI publishing |
| 14 | C1 | [14-c1-otel-host-agent.md](14-c1-otel-host-agent.md) | The first companion: an allow-listed collector a customer cannot redirect |
| 15 | C2 | [15-c2-apache-ignite-single-node.md](15-c2-apache-ignite-single-node.md) | Ignite single node with its data surviving the weekly rebuild |
| 16 | C3 | [16-c3-apache-ignite-clustered.md](16-c3-apache-ignite-clustered.md) | A three node Ignite cluster rebuilt one node at a time |
| 17 | C4 | [17-c4-gridgain.md](17-c4-gridgain.md) | GridGain after a licensing review, mirroring Ignite |
| 18 | D0 | [18-d0-post-quantum-cryptography.md](18-d0-post-quantum-cryptography.md) | Post-quantum key exchange everywhere quartier configures one, and an inventory of classical signatures |

Dependency shape: 07 (B1), 00 and 01 start together; 02 builds on 01; 03 needs 07, 01
and 02; 04 builds on 03 and 07; 05 on 02 and 03; 06 hardens 03 to 05; 08 builds on 02
and 13; 09 needs 03 and 08; 10 needs 03 and 08; 11 needs 09; 12 needs 04, 10 and 11; 13
builds on 01 and 02; 14 needs 05, 09, 11 and 13; 15 needs 03, 04, 08 and 13 (its
vertical slice runs ahead on 01 to 03 with an interim install); 16 builds on 15, 04 and
07; 17 mirrors 15 and 16; 18 runs alongside everything and shares work with 08 and 09. Critical path: 07 → 03 → 04 → 16.
