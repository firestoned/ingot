<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Testing Standards

## TDD is mandatory

Red → Green → Refactor for all code changes: new features start with a failing test,
bug fixes start with a test that reproduces the bug. Exceptions: marked prototype code
(removed before merging) and mechanical refactors covered by existing tests.

## Quality gate

After ANY `.rs` change, and before every commit:

```sh
make check   # fmt + clippy -D warnings (pedantic) + test + deny
```

The task is not complete until all four pass. Clippy warnings are fixed, not allowed,
unless the allow carries a one-line justification. A change to a CRD type also runs
`make crds` and commits the result (CI fails on drift).

## Test placement (quartier convention)

- **Unit tests:** embedded `#[cfg(test)] mod tests` at the bottom of the source file.
- **Crate-level tests** (property tests, golden snapshots, the injection corpus run
  against a crate's public API): `crates/<crate>/tests/*.rs`.
- **Test-only helpers, fixtures and the corpus** live in `quartier-testkit`, which must
  never become a dependency of a shipped binary (`quartier-controller`, `quartier`).
- **Live suites** (kind): scripts under `dev/kind/`, each behind a `make kind-e2e-*`
  target that `make kind-e2e` aggregates.

## The security core is tested hardest

`quartier-schema` (the validator) and `quartier-render` (the closed primitives and every
serializer) are where a customer value could become code. They are pure (no I/O, no
clock, no network, `#![forbid(unsafe_code)]`) precisely so they can be tested without
a cluster:

1. **The injection corpus runs on every change.** `quartier-testkit` holds a corpus of
   hostile values (shell metacharacters, YAML tricks such as anchors, tags, document
   markers and multi-line scalars, XML tricks such as entities, CDATA and comment
   breakouts, cloud-config directives, path traversal, NUL and control bytes, Unicode
   confusables). Every template's every parameter is fed every entry, through the
   validator and the renderer, and the test proves each one is either rejected or lands
   in its slot as inert data, never elsewhere in the output. It runs in `make test`.
2. **The corpus grows when a new trick is found.** A bug, a review finding or a
   published technique that the corpus did not cover becomes a corpus entry in the same
   change as the fix, and the entry is proven to fail without the fix.
3. **Property tests (proptest) on quartier-schema and quartier-render**: arbitrary values
   never panic the validator, a value the validator accepts always renders, rendering is
   deterministic, and parse(render(x)) recovers x for every serializer.
4. **Fuzzing (cargo-fuzz) on the validator and the renderer**: targets live beside each
   crate (`fuzz/`); a crash found by fuzzing becomes a regression test and, when it is
   an injection, a corpus entry.
5. **Golden snapshots (insta), one set per template version.** A template version's
   rendered output is reviewed as a snapshot; a snapshot change in a released version is
   a bug unless the change is a new version. Never `cargo insta accept` blindly: read
   the diff.

## Rules the suite enforces

1. **Fail closed.** An unimplemented path returns an error, and there is a test proving
   the refusal. A permissive default is a bug. An AppInstance never reports `Ready`
   before its VM serves: a test proves the condition stays false until the readiness
   check passes.
2. **Validate twice.** A value rejected by the admission policy is also rejected by
   the controller's validator, and a test feeds the same invalid inputs to both.
3. **A fake more permissive than the real thing hides bugs.** Any behaviour a live
   test (kind, the lab hypervisor) finds that a fake (the testkit's fake banlieue API,
   an in-memory client) got wrong is fixed in the fake in the same change.
4. **A test that skips must never report success.** Live tests (`#[ignore]`) fail
   loudly when their fixture is missing.
5. **Never log or assert on secret material.** No customer values, user-data or
   OpenBao tokens in test logs; assert on structure, not on secrets.

## Live tiers

- **kind** (`make kind-e2e`, in CI as `make kind-e2e-ci`): the CRDs, the admission
  policy, RBAC and the controller's reconcile loop against a real API server, with a
  fake banlieue where a VM would be.
- **The lab hypervisor, end to end, for roadmap 03 (A3) onwards**: a real banlieue
  provider booting a real VM from rendered user-data. CI cannot run this tier (a
  GitHub-hosted runner cannot reach the lab cluster). So the rule is: **whenever a
  change touches the controller's VM path, prove it on the lab cluster by hand before
  merge**, and state the result in the report and the PR (`PASS`, the AppInstance, the
  template version, the time to `Ready`).

What counts as the controller's VM path: `quartier-banlieue`; anything in
`quartier-controller` that creates, replaces or deletes a VirtualMachine, its disks or its
user-data Secret, or that sets `Ready`; the renderer's cloud-config output; and the
interim first-boot install path (until roadmap 08, B2, ships images).

A green `make check` and a green CI are not a substitute: neither boots a VM. If the lab
cluster is unavailable, say so in the report and do not call the change verified.
