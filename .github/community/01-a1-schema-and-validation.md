<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 01: Schema and validation (A1)

**Status: done 2026-12-05** (exit criterion met 2026-11-30). The parameter types, the validator
(`check_template`, `validate`, `Schema`), its property tests, the injection corpus and a
cargo-fuzz target are done (`crates/quartier-schema`, `fuzz/`, `make fuzz`). The admission
policy is installed with its template (ADR-0012): `quartier template policy` prints it, the
controller refuses to build until it is installed and current, and the kind tier proves
every shared invalid case refused by both (`make kind-e2e-admission`). Pattern syntax that
differs between Rust's `regex` and RE2 (`\d`, `\w`, `\s`, `\b`, the `x` flag) is refused,
and so is a `List` of `Bool`. ADR-0013 records the vocabulary and bounds the admission
policy's CEL cost: a template whose policy could exceed half the API server's limits is
refused by the template check, and the kind tier proves a template at that bound is
admitted. The fuzz target runs in CI (the build workflow's `fuzz` job).

## Scope

Template parameter types (bool, int, enum, pattern string, bounded list, locked),
validator, generated CEL admission policy.

**Size:** M (3 to 4 weeks, one engineer working focused).

Part of the security core with roadmap 02 (A2): nothing downstream should start before
the injection corpus exists, because it is the regression suite for every later template.

## Exit criteria

> Invalid values rejected at admission and again in the controller, property tests and fuzzing on the validator pass

## Tasks

- [x] Parameter types in `quartier-schema`: `bool`, `int` (bounds), `enum`, pattern
      `string` (RE2 syntax, linear time, length bound), bounded `list` (item type, max
      length), `locked` (a template value the instance cannot set)
- [x] The template's parameter schema in `AppTemplate` (`quartier-api`), the values in
      `AppInstance`; unknown keys rejected, never ignored
- [x] Validator: pure (no I/O, `#![forbid(unsafe_code)]`), returns every violation with
      the parameter's path, never a partial accept
- [x] Generated CEL admission policy (`ValidatingAdmissionPolicy` and binding) per
      template version, from the same schema the validator reads
      (`crates/quartier-schema/src/admission.rs`)
- [x] The admission policy installed for each template, so invalid values are refused at
      admission: installed with the template, checked (never written) by the controller
      (ADR-0012)
- [x] The controller re-validates every AppInstance before rendering, whatever admission
      said; a failure sets a condition with the violations and renders nothing
- [x] One set of invalid inputs fed to both the admission policy (kind) and the
      validator (unit), so the two cannot drift
      (`dev/examples/apache-ignite-invalid-values.json`)
- [x] Property tests (proptest): arbitrary values never panic; accepted values satisfy
      every bound; locked values can never be overridden
- [x] Fuzzing (cargo-fuzz) on the validator (`make fuzz`): one target, `validate`, with a
      parameter of every type in one set rather than a target per type; it ran 156k inputs
      in 60 seconds clean. In CI on every change since 2026-12-05 (`build.yaml`, job `fuzz`)
- [x] The first injection corpus entries in `quartier-testkit` run against the validator
- [x] ADR for the parameter vocabulary (ADR-0013), with the CEL cost bound: the template
      check refuses a policy that could cost more than half the API server's per-expression
      limit or per-policy budget, or that `kubectl apply` cannot carry; the kind tier admits
      the largest instance of `dev/examples/cel-cost-bound.yaml`; threat-model pass

## Dependencies

Roadmap 00 (the CRD types and the generator). Starts together with roadmap 00 and
roadmap 07 (B1): the validator is one of the two longest-lead items.

## Risks and open questions

- **Renderer injection bug** (shared with roadmap 02): a customer value becomes root code
  on first boot. Mitigation: closed vocabulary, injection corpus, fuzzing, validation in
  admission and in the controller.
- CEL cost limits: a long bounded list or a complex pattern can exceed the API server's
  CEL cost budget. Resolved by ADR-0013: the template check refuses a schema whose policy
  could exceed half of either limit, and the kind tier proves the bound on a real API
  server. Revisit when the pinned Kubernetes version changes the cost model (the kind
  suite fails first).
- Pattern semantics differ between CEL's RE2 and the Rust `regex` crate at the edges;
  restrict patterns to the common subset and test both.
