<!-- Copyright (c) 2026 Erick Bourgeois, quartier -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# GitHub Workflows & CI/CD Standards

Same standards as banlieue (`firestoned/banlieue` → `.claude/rules/github-workflows.md`)
and mediatore, restated for this repo:

1. **Composite actions come from `firestoned/github-actions`.** Never replace one with
   a direct action call; version bumps happen in that repo, then the pinned ref here.
2. **Workflows are Makefile-driven.** A workflow installs tools, sets env vars, and
   calls `make <target>`. No multi-line bash in `run:` beyond trivial tool setup; the
   same target must work locally.
3. **Reusable and composable.** New workflows support `workflow_call` (and
   `workflow_dispatch` where useful) alongside their own triggers.
4. **Every third-party action is SHA-pinned** with the version in a trailing comment
   (Scorecard Pinned-Dependencies). Containers are pinned by tag and digest. Dependabot
   keeps the pins current.
5. **Top-level `permissions: contents: read`.** Jobs that need more declare it at the
   job level with a comment saying why. A pull request never logs in to a registry:
   image builds on a PR run in a separate `-check` job with `contents: read` alone.
6. **Every workflow keeps a `concurrency` block** with the comment explaining it; a
   release is never cancelled, and cross-event preemption is `make ci-preempt`.
7. **No `paths:` filter on a required check**: a check that never triggers blocks the
   PR forever.
8. **SPDX headers** on every workflow file.

Before adding a workflow: can it be a job in an existing one? Is it reusable? Does it
duplicate logic that belongs in the Makefile?
