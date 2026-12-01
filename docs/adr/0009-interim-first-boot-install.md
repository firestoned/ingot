<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0009: Interim first-boot install for templates

**Status:** Accepted · **Date:** 2026-11-30

## Context

The target is one immutable image per template version, built by the image pipeline
(roadmap 08) with the application already installed, signed, and pinned by digest. That pipeline
is a large piece of work in other repositories. Proving the controller, the renderer and the
first template end to end should not wait for it.

## Decision

Until roadmap 08 delivers per-template images, a template installs its application at first boot.

1. The VM boots a generic, cloud-init capable banlieue `VMImage` named by the template
   (`spec.machine.imageName`).
2. **Packages** the template names (`spec.workload.packages`) are installed by cloud-init from the
   distribution's signed repositories. They are platform-chosen and never customer-settable.
3. **Artifacts** the template names (`spec.workload.artifacts`) are downloaded over `https://` and
   checked against a SHA-512 the template pins before anything uses them; a mismatch fails the
   boot.
4. Nothing else is fetched at boot. The commands that install and start the workload are fixed by
   its builder in `quartier-render` (ADR-0004).

## Consequences

- **Boot time.** A VM takes minutes longer to serve, which the readiness probe and the
  replacement's timeouts must allow for, and which every weekly rebuild pays.
- **Egress.** VMs need outbound access to the package mirror and the artifact hosts at boot. A
  deployment can point both at internal mirrors; the template's URLs and pins are the allow-list.
- **Supply chain.** Integrity rests on the distribution's repository signatures and on the
  template's SHA-512 pins, not yet on a signed image with an SBOM. A pin is updated only in a new
  template version, so a changed upstream file fails closed.
- **Reproducibility.** Two VMs built a week apart may get different package versions within the
  same release; the per-template image removes that.
- When roadmap 08 lands, `packages` and `artifacts` move into the image build and this ADR is
  superseded.
