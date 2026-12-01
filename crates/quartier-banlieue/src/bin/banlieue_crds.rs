// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! Prints banlieue's `VirtualMachine` CRD, rendered from the pinned `banlieue-api`, so a kind
//! cluster has exactly the schema the controller was compiled against. JSON, as a `v1/List`,
//! which `kubectl apply -f` takes.

use banlieue_api::banlieue::VirtualMachine;
use banlieue_api::crdgen_support::prepared;
use kube::CustomResourceExt;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `prepared` is what banlieue's own crdgen applies: the raw derive output is not what
    // the API server accepts (nullable enums, descriptions).
    let list = serde_json::json!({
        "apiVersion": "v1",
        "kind": "List",
        "items": [prepared(VirtualMachine::crd())],
    });
    println!("{}", serde_json::to_string_pretty(&list)?);
    Ok(())
}
