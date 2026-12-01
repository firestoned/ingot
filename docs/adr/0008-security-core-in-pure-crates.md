<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0008: The security core in pure crates

**Status:** Accepted · **Date:** 2026-11-30

## Context

Two pieces of quartier decide whether a customer can reach root on a VM: the validator, which
decides what values are accepted, and the renderer, which decides what those values become.
Code that does I/O, talks to a cluster or runs async is hard to fuzz and slow to test
exhaustively, and bugs in it are found late.

## Decision

The security core lives in two pure crates, and the controller is a thin shell around them.

1. **`quartier-schema`** (parameter types, bounds, locked values, the validator) and
   **`quartier-render`** (closed primitives, output formats, settings ingest, claims and conflict
   checks) do no I/O, no async and no networking. Their inputs are values; their outputs are
   values or a typed refusal.
2. **`#![forbid(unsafe_code)]`** in both, on top of the workspace's own `unsafe_code = "forbid"`.
3. **Property tests** (proptest) on both: any value the validator accepts renders; any value it
   refuses names its parameter and rule; any rendered document parses back.
4. **Fuzzing** with cargo-fuzz on the validator and the renderer.
5. **The injection corpus is the regression suite.** `quartier-testkit` holds hostile values (shell
   metacharacters, YAML and XML structure, control characters, encodings) fed through every
   string slot of every template on every change. A new class of trick found anywhere is added
   there first, and no template ships before the corpus runs against it.
6. **Golden snapshots** (insta) per template and version pin the rendered output.

## Consequences

- The whole security core is tested in `make check`, without a cluster, on every commit.
- The controller cannot add a shortcut around validation: rendering takes a `Validated`, which
  only the validator constructs.
- Nothing downstream of roadmaps 01 and 02 starts before the injection corpus exists.
