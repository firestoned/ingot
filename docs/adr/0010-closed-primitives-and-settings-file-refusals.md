<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# ADR-0010: The closed primitive set, and what a settings file refuses

**Status:** Accepted · **Date:** 2026-11-30

## Context

ADR-0003 closes the vocabulary a customer can reach, and ADR-0004 builds every output from
typed data. Neither says which primitives a template renders to, or what happens to a value
that is valid for its parameter but means something to the program reading the file it
lands in. Apache Ignite (roadmap 15) is the first template, and its settings file is Spring
XML, which evaluates `#{...}` (SpEL) and `${...}` (placeholders) inside property values even
after XML escaping has done its job.

## Decision

1. **The primitives are closed:** `File`, `Directory`, `User`, `Unit` (a systemd service),
   `Artifact` (an `https://` download pinned by SHA-512, optionally unzipped) and `Package`
   (named by the template, never by a customer, interim under ADR-0009). They are Rust types
   in `crates/quartier-render/src/primitives.rs` and `unit.rs`; nothing else reaches
   cloud-config.
2. **Paths are checked, not trusted:** absolute, normalized, no `..`, within an allow-list
   of per-application prefixes (`/etc/<app>`, `/opt/<app>`, `/var/lib/<app>`,
   `/etc/systemd/system/<unit>`). Modes never carry setuid, setgid or sticky bits and are never
   world-writable. Owners are root or the workload's own users.
3. **Units never run as root,** carry a fixed hardening block (`NoNewPrivileges`,
   `ProtectSystem=strict`, `PrivateTmp`, `ReadWritePaths` limited to the workload's state),
   and refuse any value containing a control character rather than escaping it. `ExecStart`
   is an argv vector, each element quoted by the renderer.
4. **cloud-config carries file contents as base64** (`encoding: b64`), so no customer value
   is ever parsed as YAML by cloud-init, and `runcmd` holds only fixed argv arrays the
   renderer emits, beginning `set -e` so a failed digest check stops the boot.
5. **A settings file refuses what its reader would interpret,** after its serializer has
   escaped what it would parse. For Spring XML that is `#{` and `${` anywhere in a value,
   control characters, Unicode noncharacters, and values over 255 bytes. Each new settings
   format records its own list here, in the ADR that introduces it.
6. **Claims are checked before output:** every workload declares its TCP ports, paths,
   users and units; a duplicate, or a path nested in another workload's path, is a
   `Conflict` (roadmap 05 reuses this for companions).

## Consequences

- A new capability for a template is a new primitive, which is a code change reviewed with
  the security core, not a template edit.
- The injection corpus in `crates/quartier-testkit` drives every string slot of every template
  through the renderer and asserts the parsed output is unchanged apart from that slot.
- Spring's own expression languages are unreachable from customer values. A legitimate value
  containing `${` (unlikely for a cluster label) is refused, and the template author must
  narrow the parameter's pattern instead.
