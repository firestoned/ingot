// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! `quartier`: the template author's command line.

use clap::Parser;

fn main() -> anyhow::Result<()> {
    quartier_cli::run(&quartier_cli::Cli::parse())
}
