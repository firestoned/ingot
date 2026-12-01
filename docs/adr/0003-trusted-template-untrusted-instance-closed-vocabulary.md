<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0003: Trusted template, untrusted instance, closed vocabulary

**Status:** Accepted · **Date:** 2026-11-30

## Context

cloud-init user-data runs as root on first boot. Any path by which a customer's bytes become
user-data, a script, a unit file or a configuration file with an `include` is a path to root on
the VM, and from there to whatever the VM can reach. The usual escape hatches ("bring your own
cloud-config", "extra files", "pre-start hook") are exactly those paths.

## Decision

Two resources with two trust levels, and a closed vocabulary between them.

1. **`AppTemplate` is trusted code.** Cluster-scoped, written and versioned by the platform team,
   reviewed like any code. It declares the parameters a customer may set and the workload it
   renders (`crates/quartier-api/src/template.rs`).
2. **`AppInstance` is untrusted data.** Namespaced, written by a customer. It names a template
   and an exact version, and sets values for that template's parameters
   (`crates/quartier-api/src/instance.rs`). It has no field for cloud-config, scripts, files,
   packages, images or machine shapes, and never will.
3. **Values are validated against the template's parameters and nothing else.** Typed (`Bool`,
   `Int`, `Enum`, `String`, `List`), bounded (minimum and maximum, `maxLength`, `maxItems`),
   patterned (anchored, linear-time RE2), or locked to the template's default. The same checks run
   at admission and again in the controller before anything is rendered.
4. **A settings upload is parsed, not passed through.** Where a workload accepts a settings file
   (Ignite's XML first), the controller parses it, keeps only the allow-listed elements and
   attributes with values that pass their own types, and re-serializes the result from typed data
   (ADR-0004). The customer's bytes never reach the VM.
5. **Refusals never echo the value.** An error or condition names the parameter and the rule it
   broke, not the value, which is customer data and may be hostile.

## Consequences

- The customer-facing surface is a list of typed knobs per template. A need outside it is a new
  template version, written and reviewed by the platform team.
- The validator is security-critical and is held to that standard (ADR-0008).
- Templates themselves are a supply-chain asset: from roadmap 13 they are published as signed
  OCI artifacts and admitted only from an allow-listed registry.
