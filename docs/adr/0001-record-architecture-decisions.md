<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0001: Record architecture decisions

**Status:** Accepted · **Date:** 2026-11-30

## Context

quartier turns customer data into code that runs as root on a VM's first boot. Where trust lives,
what a customer may say and how the output is built are the product, not implementation
detail, and they must be written down before the code that depends on them.

## Decision

Use ADRs in this directory, numbered `NNNN` with four digits and never renumbered, one decision
each, following the `ADR → CALM → TDD → implement → docs → threat model` cycle that banlieue
and mediatore use. A decision is not made until its ADR is Accepted. A later ADR that changes an
earlier one amends it in place, with a dated note that links the amending record.

## Consequences

- Every change to a trust boundary, a CRD's shape, the template vocabulary, an output format or
  the controller's permissions links the ADR it implements or amends.
- The CALM model and the threat model cite ADRs by number, and the threat model is stamped with
  the ADR range its last full pass covered.
