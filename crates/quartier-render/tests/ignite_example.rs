// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The shipped Apache Ignite example, end to end through the pure crates: the template
//! passes its own check, the example instance validates, and the render serves the thin
//! client first. Mutated instances are refused at validation, before rendering.

use std::path::PathBuf;

use quartier_api::{AppInstance, AppTemplate};
use quartier_render::{RenderContext, render};

fn example(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/apache-ignite")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn template() -> AppTemplate {
    serde_saphyr::from_str(&example("apptemplate.yaml")).expect("the template parses")
}

fn instance() -> AppInstance {
    serde_saphyr::from_str(&example("appinstance.yaml")).expect("the instance parses")
}

fn ctx() -> RenderContext {
    RenderContext {
        namespace: "default".into(),
        name: "orders-cache".into(),
        hostname: "orders-cache".into(),
    }
}

#[test]
fn the_example_template_checks_validates_and_renders() {
    let t = template();
    let i = instance();
    assert_eq!(i.spec.template_ref.version, t.spec.version);
    quartier_schema::check_template(&t.spec.parameters).expect("the template is self-consistent");
    let values = quartier_schema::validate(&t.spec.parameters, &i.spec.values)
        .expect("the example validates");
    let rendered = render(&t.spec, &values, &ctx()).expect("the example renders");
    assert!(rendered.user_data.starts_with("#cloud-config\n"));
    assert_eq!(
        rendered.ports[0].port, 10800,
        "the thin client is the probe port"
    );
    assert_eq!(rendered.digest.len(), 64);
}

#[test]
fn a_locked_or_unknown_or_hostile_value_never_reaches_the_renderer() {
    let t = template();
    for (key, value) in [
        ("thinClientPort", serde_json::json!(10801)),
        ("runcmd", serde_json::json!(["id"])),
        ("clusterName", serde_json::json!("a\nruncmd: [id]")),
        ("heapMiB", serde_json::json!("2048")),
        ("walMode", serde_json::json!("NONE")),
    ] {
        let mut i = instance();
        i.spec.values.insert(key.into(), value);
        assert!(
            quartier_schema::validate(&t.spec.parameters, &i.spec.values).is_err(),
            "{key} must be refused"
        );
    }
}

#[test]
fn the_same_inputs_render_the_same_digest() {
    let t = template();
    let v = quartier_schema::validate(&t.spec.parameters, &instance().spec.values).expect("valid");
    let a = render(&t.spec, &v, &ctx()).expect("renders");
    let b = render(&t.spec, &v, &ctx()).expect("renders");
    assert_eq!(a.digest, b.digest);
}
