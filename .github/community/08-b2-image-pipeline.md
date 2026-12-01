<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 08: Image pipeline (B2)

**Status: not started.** Until it exists, templates install their software at first
boot from digest-pinned artifacts (ADR-0009, the interim first-boot install).

## Scope

One immutable image per template version via OSArtifact and Kairos, tmpfs overlay on
root, vSphere template handling without Content Library, digest pinning, SBOM, signature.

**Size:** L (6 weeks or more, one engineer working focused).

## Exit criteria

> A new template version produces a signed image and a vSphere template with no manual step, the weekly rebuild picks up a patched base image

## Tasks

- [ ] One image per template version, built with Kairos OSArtifact from the template's
      declared artifacts
- [ ] tmpfs overlay on root; state only on retained data disks
- [ ] Minimal image: noexec mounts where possible, user namespaces off, no compilers
- [ ] vSphere template handling without Content Library
- [ ] Digest pinning end to end: the template version names the image by digest
- [ ] CycloneDX SBOM and a Cosign signature per image; the controller refuses an
      unsigned or unpinned image
- [ ] A patched base image triggers new images for every live template version; the
      weekly rebuild (roadmap 04) picks them up
- [ ] Retire the interim first-boot install (ADR-0009) for every template moved over
- [ ] ADR for the pipeline and its trust chain; threat-model pass

## Dependencies

Roadmap 02 (template versions and their artifacts) and roadmap 13 (template
publishing). Feeds roadmap 04 (patched base images), roadmap 10 (sshd hardening and
principals files baked in) and roadmap 15 (the Ignite image).

## Risks and open questions

- **Local privilege escalation in the guest**: an unprivileged shell reaches root and
  undoes the locks. Mitigation: minimal image, noexec mounts, user namespaces off,
  weekly rebuild, fast patch cadence.
