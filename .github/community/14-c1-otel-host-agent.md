<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 14: OTEL host agent (C1)

**Status: not started.**

## Scope

Custom collector from the OpenTelemetry Collector Builder with allow-listed components
only, locked exporter, mTLS, bounded disk queue, knobs for log paths, scrape targets and
sampling.

**Size:** M (3 to 4 weeks, one engineer working focused).

The first companion: it exercises composition (roadmap 05).

## Exit criteria

> Runs beside a primary in one VM, a customer cannot redirect or disable telemetry

## Tasks

- [ ] Collector built with the OpenTelemetry Collector Builder from allow-listed
      components only; SBOM and signature
- [ ] Exporter locked by the template to the gateway (roadmap 11), mTLS with the VM's
      SVID (roadmap 09)
- [ ] Bounded disk queue
- [ ] Typed knobs: log paths (from the primary's declared readable files), scrape
      targets, sampling; no free-form collector configuration
- [ ] Collector YAML built from typed structures and serialized, never templated
- [ ] Golden snapshots and the injection corpus over every knob
- [ ] A primary plus the agent in one VM on the lab hypervisor, by hand; a customer
      value that tries to redirect or disable telemetry is rejected
- [ ] Post-quantum (`.claude/rules/post-quantum.md`): the agent's mTLS exporter offers
      `X25519MLKEM768` first, tested

## Dependencies

Roadmap 05 (composition), roadmap 09 (mTLS), roadmap 11 (the gateway it exports to) and
roadmap 13 (the authoring kit).

## Risks and open questions

- A log path knob is a read capability inside the guest; the allow-list is the primary's
  declared readable files, never a pattern a customer supplies.
