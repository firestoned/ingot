<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0007: Deployment by raw manifests and kustomize, permissive licenses only

**Status:** Accepted · **Date:** 2026-11-30

## Context

quartier is deployed beside banlieue and mediatore, which ship raw Kubernetes manifests composed
with kustomize. A Helm chart would add a templating layer over YAML (the thing ADR-0004 rejects
for the VM) and a second way to install. quartier is also distributed to organisations whose
policies forbid copyleft and source-available licenses in shipped software.

## Decision

1. **Raw manifests and kustomize, no Helm.** `deploy/base` holds the namespace (Pod Security
   `restricted`), the CRDs generated from the Rust types (`make crds`), the ServiceAccount, the
   RBAC and the Deployment. An environment is an overlay. A release publishes one rendered
   manifest with the image pinned by digest (`make release-assets`).
2. **Permissive or foundation-governed licenses only.** `cargo deny` (`deny.toml`) allows
   Apache-2.0, MIT, BSD, ISC and a few equivalents; GPL, AGPL, LGPL, SSPL and BUSL fail the build
   by not being on the list. Unknown registries and git sources are denied, with banlieue's
   repository the one git source allowed.
3. **One static binary in a minimal image.** The controller is a static musl binary on a
   distroless base, non-root, with a read-only root filesystem (`Dockerfile`).

## Consequences

- Installing quartier is `kubectl apply -k`; nothing renders in the cluster but kustomize.
- A useful crate under a disallowed license is not used; the alternative is written or found.
- Templates record the license of the application they install (`spec.license`), and a
  commercial edition is reviewed before an image is built (roadmap 17).
- Each release carries a CycloneDX SBOM (`make sbom`) and signed artifacts.
