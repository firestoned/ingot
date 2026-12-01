<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0004: No string-template engine

**Status:** Accepted · **Date:** 2026-11-30

## Context

The common way to produce cloud-config, XML or YAML from values is a text template (Jinja,
Handlebars, Go templates). Each one makes escaping the author's job, in every slot, for every
output syntax, and a single missed quote turns a value into structure: a newline that opens a new
YAML key, a `<` that opens an XML element, a `$(...)` that lands in a shell. An injection bug in
the renderer means a customer value becomes root code on first boot.

## Decision

quartier has no general string-template engine, and none may be added.

1. **Every output format is built as typed data and serialized.** The renderer builds a Rust
   value for the document (the cloud-config, the Ignite settings, later the collector
   configuration) and hands it to a serializer, which owns escaping.
2. **cloud-config through serde-saphyr.** `serde_yaml` is archived upstream and is banned in
   `deny.toml`; serde-saphyr is safe Rust, maintained, and already what the CRD generator uses.
3. **XML through quick-xml.** Ignite's Spring XML is written with quick-xml's writer from typed
   elements, never concatenated.
4. **File contents travel base64 in `write_files`.** A rendered file is placed with
   `encoding: b64`, so its bytes are opaque to the YAML around it and arrive exactly as rendered.
5. **No customer value is ever interpolated into a shell command.** Commands in `runcmd` and unit
   `ExecStart` lines are fixed by the workload builder; a value reaches the workload through a
   file it reads.

## Consequences

- The renderer is more code than a template file would be, and a new workload kind is a Rust
  builder, reviewed and tested, not a text file.
- Escaping bugs become serializer bugs, which are found once and fixed for every template.
- The injection corpus (`crates/quartier-testkit/src/injection.rs`) is checked against the
  *parsed* output: a hostile value must appear only where its slot puts it, byte for byte.
- Rendered cloud-config is checked with `cloud-init schema` in CI.
