// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! Writes quartier's CRDs as YAML: to stdout, or one file per CRD into `--out-dir`, which is
//! how `make crds` populates `deploy/base/crds/`.

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser)]
#[command(
    name = "crdgen",
    about = "Render quartier's CRDs from their Rust types"
)]
struct Cli {
    /// Write `<group>_<plural>.yaml` files here instead of printing to stdout.
    #[arg(long)]
    out_dir: Option<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    for (file, rendered) in quartier_api::crd::crd_yamls()? {
        match &cli.out_dir {
            Some(dir) => {
                std::fs::create_dir_all(dir)?;
                let path = dir.join(file);
                std::fs::write(&path, rendered)?;
                eprintln!("wrote {}", path.display());
            }
            None => println!("{rendered}---"),
        }
    }
    Ok(())
}
