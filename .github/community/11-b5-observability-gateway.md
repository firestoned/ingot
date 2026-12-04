<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# 11: Observability gateway (B5)

**Status: not started.**

## Scope

OTEL gateway collector in Kubernetes, tenant and VM attributes stamped from the
credential, rate and cardinality limits, boot status reported as conditions.

**Size:** M (3 to 4 weeks, one engineer working focused).

## Exit criteria

> Telemetry from two tenants stays separate even when the payload claims otherwise, a VM that fails first boot shows a condition in its AppInstance

## Tasks

- [ ] OpenTelemetry gateway collector deployed with raw manifests
- [ ] mTLS from each VM's agent with its SVID (roadmap 09); tenant and VM attributes
      stamped from the credential, overwriting whatever the payload claims
- [ ] Rate and cardinality limits per tenant and per VM
- [ ] Boot status (cloud-init result, first-boot failures) reported back and surfaced as
      a condition on the AppInstance
- [ ] A test sending a payload that claims another tenant's attributes, proving it lands
      under its own
- [ ] ADR; threat-model pass (a new listener, data crossing a boundary)
- [ ] Post-quantum (`.claude/rules/post-quantum.md`): the gateway's listener and its
      upstream offer `X25519MLKEM768` first, tested

## Dependencies

Roadmap 09 (the credential the attributes are stamped from) and roadmap 03 (conditions
on the AppInstance). Roadmap 14 (C1) is the agent that sends to it.

## Risks and open questions

- Open: who owns the gateway on the Kubernetes side, and what are its service levels?
- Boot status must travel without an in-guest agent of quartier's own (out of scope): it
  rides the OTEL agent or a banlieue status field.
