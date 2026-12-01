<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# quartier

> **quartier** (French: *a quarter*, a neighbourhood of a town; IPA /kaʁ.tje/, "kar-TYAY")
>
> Vetted applications on [banlieue](https://github.com/firestoned/banlieue) VMs. quartier turns
> a customer's typed request into a virtual machine that runs an application the platform team
> wrote and tested, with no customer-written cloud-config anywhere in the path, and rebuilds it
> from the same template at least once a week.

banlieue schedules VMs and stays generic: it boots an image with the user-data it is given and
knows nothing about applications. quartier is the layer above it that knows applications.

- **Template.** The platform team writes an `AppTemplate`: cluster-scoped, versioned, reviewed
  like code. It declares the parameters a customer may set and the workload it runs.
- **Instance.** A customer writes an `AppInstance` in their namespace: a template name, an exact
  version, and values for that template's parameters. Nothing else.
- **Build.** The controller validates the values against the template, renders the cloud-init
  user-data itself from typed data, stores it in a Secret and creates a banlieue
  `VirtualMachine` that boots from it.
- **Serve.** When the application answers its probe, the instance reports `Ready` with an
  address, and a connection Secret in the customer's namespace says how to reach it.
- **Rebuild.** On every change the VM is replaced by a fresh one cast from the same template, and
  from roadmap 04 at least every 7 days too. Nothing is patched in place.

## Where to start

- [Getting started](guides/getting-started.md): install the controller next to banlieue, apply
  the Apache Ignite example, read its status and its connection Secret.
- [Authoring templates](guides/authoring-templates.md): write an `AppTemplate`, check it with
  `quartier template lint` and see what it renders with `quartier template render --dry-run`.
- [Templates and instances](design/templates.md): the template format field by field, the
  parameter types, and what an instance may say.
- [Design](design/index.md): the crates, what each owns, and how an `AppInstance` becomes a
  serving VM, condition by condition.
- [Testing tiers](guides/testing.md): unit, property and golden tests, the injection corpus,
  cloud-init's schema, fuzzing, kind, and the lab hypervisor.
- [System architecture](architecture/diagrams/system.md) and
  [flows](architecture/diagrams/flows.md), rendered from the
  [CALM](https://calm.finos.org/) architecture-as-code model.
- [ADRs](adr/0001-record-architecture-decisions.md): every decision that shaped the trust
  model, the output formats and the VM lifecycle.
- [Threat model](security/threat-model.md): the living STRIDE pass over every trust boundary,
  with what is built and what is still planned.

## Project

quartier is Apache-2.0 licensed and developed in the open at
[firestoned/quartier](https://github.com/firestoned/quartier). The roadmap status board lives in
[`ROADMAPS.md`](https://github.com/firestoned/quartier/blob/main/ROADMAPS.md).
