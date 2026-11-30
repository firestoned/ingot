// Copyright (c) 2026 Erick Bourgeois, ingot
// SPDX-License-Identifier: Apache-2.0

//! `ingot`: the template author's command line.

use clap::Parser;

fn main() -> anyhow::Result<()> {
    ingot_cli::run(&ingot_cli::Cli::parse())
}
