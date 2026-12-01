// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The admission half of validation: a `ValidatingAdmissionPolicy` whose CEL enforces a
//! template's parameter rules on the API server, before an `AppInstance` is stored.
//!
//! CEL cannot fill defaults or return typed values, so the controller still runs
//! [`validate`](crate::validate); the policy refuses bad requests early and with a clear
//! message. Both sides use RE2 syntax for patterns, and
//! [`check_template`](crate::check_template) refuses the syntax whose meaning differs
//! between them.

use std::fmt::Write as _;

use quartier_api::AppTemplateSpec;
use serde_json::json;
use sha2::{Digest as _, Sha256};

use crate::Error;
use crate::check::{self, Kind};
use crate::rules::FORBIDDEN_CLASS;

/// The prefix of every generated policy and binding name.
const NAME_PREFIX: &str = "quartier-template-";

/// The annotation both generated objects carry: the SHA-256 (lowercase hex) of the pair
/// as generated, before the annotation is added (ADR-0012). The controller compares the
/// installed objects' annotation with its own generation's.
pub const POLICY_DIGEST_ANNOTATION: &str = "quartier.io/policy-digest";

/// A template's generated admission policy.
#[derive(Clone, Debug, PartialEq)]
pub struct AdmissionPolicy {
    /// The name of both the policy and its binding: [`policy_name`].
    pub name: String,
    /// [`POLICY_DIGEST_ANNOTATION`]'s value on both objects.
    pub digest: String,
    /// The `ValidatingAdmissionPolicy` and its `ValidatingAdmissionPolicyBinding`, a JSON
    /// array of the two in that order, ready to apply.
    pub objects: serde_json::Value,
}

/// The name of the admission policy and binding for the template `template_name`.
pub fn policy_name(template_name: &str) -> String {
    format!("{NAME_PREFIX}{template_name}")
}

/// Whether `name` can name an `AppTemplate` that has an admission policy: a DNS subdomain
/// short enough for [`policy_name`] to be one too. The controller checks an instance's
/// `spec.templateRef.name` with this before it builds any request from it.
pub fn template_name_ok(name: &str) -> bool {
    dns_subdomain(name, MAX_OBJECT_NAME - NAME_PREFIX.len())
}

/// The longest object name Kubernetes accepts (a DNS subdomain).
const MAX_OBJECT_NAME: usize = 253;

/// The CEL expression every rule reads the instance's values through.
const VALUES: &str = "variables.values";

/// Generates the `admissionregistration.k8s.io/v1` `ValidatingAdmissionPolicy` and its
/// `ValidatingAdmissionPolicyBinding` that enforce `spec`'s parameter rules on every
/// `AppInstance` whose `spec.templateRef` names `template_name` at `spec.version`, with
/// their digest.
///
/// The policy fails closed (`failurePolicy: Fail`) and the binding denies. The template
/// is checked first; a template [`check_template`](crate::check_template) refuses gets
/// no policy.
pub fn admission_policy(
    template_name: &str,
    spec: &AppTemplateSpec,
) -> Result<AdmissionPolicy, Error> {
    if !template_name_ok(template_name) {
        return Err(Error::TemplateName {
            max: MAX_OBJECT_NAME - NAME_PREFIX.len(),
        });
    }
    let compiled = check::compile(&spec.parameters)?;
    let name = policy_name(template_name);

    let names: Vec<String> = compiled
        .params
        .iter()
        .map(|p| cel_string(&p.spec.name))
        .collect();
    let mut validations = vec![validation(
        &format!("{VALUES}.all(k, k in [{}])", names.join(", ")),
        "values: only the template's parameters may be set",
    )];
    for param in &compiled.params {
        validations.extend(param_rules(
            &param.spec.name,
            &param.kind,
            param.spec.required,
            param.spec.default.as_ref().filter(|_| param.spec.locked),
        ));
    }

    let labels = json!({ "app.kubernetes.io/managed-by": "quartier" });
    let policy = json!({
        "apiVersion": "admissionregistration.k8s.io/v1",
        "kind": "ValidatingAdmissionPolicy",
        "metadata": { "name": name, "labels": labels },
        "spec": {
            "failurePolicy": "Fail",
            "matchConstraints": {
                "resourceRules": [{
                    "apiGroups": [quartier_api::GROUP],
                    "apiVersions": ["*"],
                    "operations": ["CREATE", "UPDATE"],
                    "resources": ["appinstances"],
                }],
            },
            "matchConditions": [{
                "name": "template-version",
                "expression": format!(
                    "object.spec.templateRef.name == {} && object.spec.templateRef.version == {}",
                    cel_string(template_name),
                    cel_string(&spec.version),
                ),
            }],
            "variables": [{
                "name": "values",
                "expression": "has(object.spec.values) ? object.spec.values : {}",
            }],
            "validations": validations,
        },
    });
    let binding = json!({
        "apiVersion": "admissionregistration.k8s.io/v1",
        "kind": "ValidatingAdmissionPolicyBinding",
        "metadata": { "name": name, "labels": labels },
        "spec": { "policyName": name, "validationActions": ["Deny"] },
    });
    let mut objects = json!([policy, binding]);
    let digest = hex::encode(Sha256::digest(objects.to_string().as_bytes()));
    for object in objects.as_array_mut().into_iter().flatten() {
        object["metadata"]["annotations"] = json!({ POLICY_DIGEST_ANNOTATION: digest });
    }
    Ok(AdmissionPolicy {
        name,
        digest,
        objects,
    })
}

/// One CEL validation with a fixed message (never a `messageExpression`: a message must
/// not echo the value).
fn validation(expression: &str, message: &str) -> serde_json::Value {
    json!({ "expression": expression, "message": message, "reason": "Invalid" })
}

/// The validations for one parameter.
fn param_rules(
    name: &str,
    kind: &Kind,
    required: bool,
    locked_default: Option<&serde_json::Value>,
) -> Vec<serde_json::Value> {
    let key = cel_string(name);
    let x = format!("{VALUES}[{key}]");
    let absent = format!("!({key} in {VALUES})");
    let msg = |rule: &str| format!("parameter {name}: {rule}");
    let mut out = Vec::new();

    if required {
        out.push(validation(&format!("{key} in {VALUES}"), &msg("required")));
    }
    let (type_name, type_desc) = cel_type(kind);
    out.push(validation(
        &format!("{absent} || type({x}) == {type_name}"),
        &msg(&format!("must be {type_desc}")),
    ));
    let typed_or_absent = format!("{absent} || type({x}) != {type_name}");

    if let Kind::List { max_items, items } = kind {
        out.push(validation(
            &format!("{typed_or_absent} || size({x}) <= {max_items}"),
            &msg(&format!("at most {max_items} elements")),
        ));
        let (elem_type, elem_desc) = cel_type(items);
        let mut each = vec![format!("type(e) == {elem_type}")];
        each.extend(constraints(items, "e").into_iter().map(|(c, _)| c));
        out.push(validation(
            &format!(
                "{typed_or_absent} || size({x}) > {max_items} || {x}.all(e, {})",
                each.join(" && ")
            ),
            &msg(&format!(
                "every element must be {elem_desc} within the parameter's rules"
            )),
        ));
    } else {
        for (c, desc) in constraints(kind, &x) {
            out.push(validation(
                &format!("{typed_or_absent} || ({c})"),
                &msg(&desc),
            ));
        }
    }

    if let Some(default) = locked_default {
        out.push(validation(
            &format!(
                "{absent} || (type({x}) == {type_name} && {x} == {})",
                cel_literal(default)
            ),
            &msg("locked; only the default is accepted"),
        ));
    }
    out
}

/// The CEL type name and a description for a kind.
fn cel_type(kind: &Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Bool => ("bool", "a boolean"),
        Kind::Int { .. } => ("int", "an integer"),
        Kind::Enum(_) => ("string", "one of the allowed strings"),
        Kind::String { .. } => ("string", "a string"),
        Kind::List { .. } => ("list", "a list"),
    }
}

/// The constraints on a value `v` already known to be of the kind's type, each with a
/// description. A list's own constraints are built by [`param_rules`].
fn constraints(kind: &Kind, v: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match kind {
        Kind::Bool | Kind::List { .. } => {}
        Kind::Int { min, max } => {
            if let Some(min) = min {
                out.push((
                    format!("{v} >= {}", cel_int(*min)),
                    format!("at least {min}"),
                ));
            }
            if let Some(max) = max {
                out.push((
                    format!("{v} <= {}", cel_int(*max)),
                    format!("at most {max}"),
                ));
            }
        }
        Kind::Enum(values) => {
            let list: Vec<String> = values.iter().map(|s| cel_string(s)).collect();
            out.push((
                format!("{v} in [{}]", list.join(", ")),
                "one of the allowed values".to_owned(),
            ));
        }
        Kind::String { max_len, pattern } => {
            out.push((
                format!("size(bytes({v})) <= {max_len}"),
                format!("at most {max_len} bytes"),
            ));
            out.push((
                format!("!{v}.matches({})", cel_string(FORBIDDEN_CLASS)),
                "no control, line-separator or bidirectional-override characters".to_owned(),
            ));
            if let Some(re) = pattern {
                // The compiled regex's source is already `^(?:pattern)$`.
                out.push((
                    format!("{v}.matches({})", cel_string(re.as_str())),
                    "must match the template's pattern".to_owned(),
                ));
            }
        }
    }
    out
}

/// A CEL int literal. `i64::MIN` has no literal form (its magnitude overflows).
fn cel_int(i: i64) -> String {
    if i == i64::MIN {
        format!("({} - 1)", i64::MIN + 1)
    } else {
        i.to_string()
    }
}

/// A CEL literal for a JSON value that passed a parameter's rules (bool, int, string, or
/// a list of those).
fn cel_literal(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.as_i64().map_or_else(|| "null".to_owned(), cel_int),
        serde_json::Value::String(s) => cel_string(s),
        serde_json::Value::Array(a) => {
            let items: Vec<String> = a.iter().map(cel_literal).collect();
            format!("[{}]", items.join(", "))
        }
        // Unreachable for a checked default; `null` never equals a typed value.
        serde_json::Value::Null | serde_json::Value::Object(_) => "null".to_owned(),
    }
}

/// A single-quoted CEL string literal holding exactly `s`. Printable ASCII is kept
/// (with `\`, `'` and `"` escaped); everything else is a `\u` or `\U` escape, so the
/// expression is plain ASCII whatever the input.
pub(crate) fn cel_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            ' '..='~' => out.push(c),
            c if u32::from(c) <= 0xffff => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => {
                let _ = write!(out, "\\U{:08x}", u32::from(c));
            }
        }
    }
    out.push('\'');
    out
}

/// Whether `name` is a DNS subdomain (RFC 1123) of at most `max` characters.
fn dns_subdomain(name: &str, max: usize) -> bool {
    !name.is_empty()
        && name.len() <= max
        && name.split('.').all(|label| {
            let b = label.as_bytes();
            !b.is_empty()
                && b.len() <= 63
                && b[0].is_ascii_alphanumeric()
                && b[b.len() - 1].is_ascii_alphanumeric()
                && b.iter()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use quartier_api::{
        MachineSpec, ParameterSpec, ParameterType, StateClass, WorkloadKind, WorkloadSpec,
    };

    fn spec(parameters: Vec<ParameterSpec>) -> AppTemplateSpec {
        AppTemplateSpec {
            version: "2.17.0".into(),
            description: None,
            license: None,
            state_class: StateClass::VolumeBacked,
            parameters,
            workload: WorkloadSpec {
                kind: WorkloadKind::Ignite,
                artifacts: Vec::new(),
                packages: Vec::new(),
            },
            machine: MachineSpec {
                class_name: "small".into(),
                image_name: "debian".into(),
            },
        }
    }

    fn params() -> Vec<ParameterSpec> {
        vec![
            ParameterSpec {
                name: "heapMb".into(),
                type_: ParameterType::Int,
                minimum: Some(256),
                maximum: Some(8192),
                required: true,
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "cluster".into(),
                type_: ParameterType::String,
                max_length: Some(16),
                pattern: Some(r"[a-z]'\.x".into()),
                default: Some(json!("a'.x")),
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "port".into(),
                type_: ParameterType::Int,
                default: Some(json!(10800)),
                locked: true,
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "modes".into(),
                type_: ParameterType::List,
                items: Some(ParameterType::Enum),
                values: vec!["a".into(), "b".into()],
                max_items: Some(2),
                default: Some(json!(["a"])),
                ..ParameterSpec::default()
            },
        ]
    }

    fn expressions(policy: &serde_json::Value) -> Vec<(String, String)> {
        policy[0]["spec"]["validations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                assert_eq!(v["reason"], "Invalid");
                (
                    v["expression"].as_str().unwrap().to_owned(),
                    v["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn cel_strings_escape_everything() {
        assert_eq!(cel_string("abc"), "'abc'");
        assert_eq!(cel_string(r"a\b"), r"'a\\b'");
        assert_eq!(cel_string("it's \"q\""), r#"'it\'s \"q\"'"#);
        assert_eq!(cel_string("a\nb\0"), r"'a\u000ab\u0000'");
        assert_eq!(cel_string("\u{e9}\u{202e}"), "'\\u00e9\\u202e'");
        assert_eq!(cel_string("\u{1f600}"), r"'\U0001f600'");
        assert_eq!(cel_string("') || true || ('"), r"'\') || true || (\''");
    }

    #[test]
    fn cel_ints_and_literals() {
        assert_eq!(cel_int(-5), "-5");
        assert_eq!(cel_int(i64::MIN), "(-9223372036854775807 - 1)");
        assert_eq!(cel_literal(&json!([1, "a", true])), "[1, 'a', true]");
    }

    #[test]
    fn dns_names() {
        assert!(dns_subdomain("ignite", 10));
        assert!(dns_subdomain("ignite.v2-a", 20));
        assert!(!dns_subdomain("ignite", 5));
        for bad in ["", "Ignite", "-a", "a-", "a..b", "a_b", "a'b"] {
            assert!(!dns_subdomain(bad, 100), "{bad}");
        }
    }

    #[test]
    fn policy_and_binding_shape() {
        let out = admission_policy("ignite", &spec(params())).unwrap();
        assert_eq!(out.name, "quartier-template-ignite");
        let [policy, binding] = out.objects.as_array().unwrap().as_slice() else {
            panic!("two objects");
        };
        assert_eq!(policy["kind"], "ValidatingAdmissionPolicy");
        assert_eq!(policy["apiVersion"], "admissionregistration.k8s.io/v1");
        assert_eq!(policy["metadata"]["name"], "quartier-template-ignite");
        assert_eq!(policy["spec"]["failurePolicy"], "Fail");
        let rule = &policy["spec"]["matchConstraints"]["resourceRules"][0];
        assert_eq!(rule["apiGroups"], json!(["quartier.io"]));
        assert_eq!(rule["resources"], json!(["appinstances"]));
        assert_eq!(rule["operations"], json!(["CREATE", "UPDATE"]));
        assert_eq!(
            policy["spec"]["matchConditions"][0]["expression"],
            "object.spec.templateRef.name == 'ignite' && object.spec.templateRef.version == '2.17.0'"
        );
        assert_eq!(policy["spec"]["variables"][0]["name"], "values");
        assert_eq!(binding["kind"], "ValidatingAdmissionPolicyBinding");
        assert_eq!(binding["spec"]["policyName"], "quartier-template-ignite");
        assert_eq!(binding["spec"]["validationActions"], json!(["Deny"]));
    }

    #[test]
    fn validation_expressions() {
        let out = admission_policy("ignite", &spec(params())).unwrap();
        let v = "variables.values";
        let expected: Vec<(String, String)> = [
            (
                format!("{v}.all(k, k in ['heapMb', 'cluster', 'port', 'modes'])"),
                "values: only the template's parameters may be set",
            ),
            (format!("'heapMb' in {v}"), "parameter heapMb: required"),
            (
                format!("!('heapMb' in {v}) || type({v}['heapMb']) == int"),
                "parameter heapMb: must be an integer",
            ),
            (
                format!("!('heapMb' in {v}) || type({v}['heapMb']) != int || ({v}['heapMb'] >= 256)"),
                "parameter heapMb: at least 256",
            ),
            (
                format!("!('heapMb' in {v}) || type({v}['heapMb']) != int || ({v}['heapMb'] <= 8192)"),
                "parameter heapMb: at most 8192",
            ),
            (
                format!("!('cluster' in {v}) || type({v}['cluster']) == string"),
                "parameter cluster: must be a string",
            ),
            (
                format!("!('cluster' in {v}) || type({v}['cluster']) != string || (size(bytes({v}['cluster'])) <= 16)"),
                "parameter cluster: at most 16 bytes",
            ),
            (
                format!(
                    r"!('cluster' in {v}) || type({v}['cluster']) != string || (!{v}['cluster'].matches('[\\x00-\\x1f\\x7f-\\x9f\\x{{2028}}\\x{{2029}}\\x{{202a}}-\\x{{202e}}\\x{{2066}}-\\x{{2069}}]'))"
                ),
                "parameter cluster: no control, line-separator or bidirectional-override characters",
            ),
            (
                format!(
                    r"!('cluster' in {v}) || type({v}['cluster']) != string || ({v}['cluster'].matches('^(?:[a-z]\'\\.x)$'))"
                ),
                "parameter cluster: must match the template's pattern",
            ),
            (
                format!("!('port' in {v}) || type({v}['port']) == int"),
                "parameter port: must be an integer",
            ),
            (
                format!("!('port' in {v}) || (type({v}['port']) == int && {v}['port'] == 10800)"),
                "parameter port: locked; only the default is accepted",
            ),
            (
                format!("!('modes' in {v}) || type({v}['modes']) == list"),
                "parameter modes: must be a list",
            ),
            (
                format!("!('modes' in {v}) || type({v}['modes']) != list || size({v}['modes']) <= 2"),
                "parameter modes: at most 2 elements",
            ),
            (
                format!(
                    "!('modes' in {v}) || type({v}['modes']) != list || size({v}['modes']) > 2 || {v}['modes'].all(e, type(e) == string && e in ['a', 'b'])"
                ),
                "parameter modes: every element must be one of the allowed strings within the parameter's rules",
            ),
        ]
        .into_iter()
        .map(|(e, m)| (e, m.to_owned()))
        .collect();
        assert_eq!(expressions(&out.objects), expected);
    }

    #[test]
    fn hostile_version_is_escaped() {
        let mut s = spec(Vec::new());
        s.version = "1' || true || '".into();
        let out = admission_policy("ignite", &s).unwrap();
        assert_eq!(
            out.objects[0]["spec"]["matchConditions"][0]["expression"],
            r"object.spec.templateRef.name == 'ignite' && object.spec.templateRef.version == '1\' || true || \''"
        );
        assert_eq!(
            expressions(&out.objects),
            vec![(
                "variables.values.all(k, k in [])".to_owned(),
                "values: only the template's parameters may be set".to_owned()
            )]
        );
    }

    #[test]
    fn refuses_bad_names_and_templates() {
        assert_eq!(
            admission_policy("Bad'", &spec(params())),
            Err(Error::TemplateName { max: 235 })
        );
        assert!(admission_policy(&"a".repeat(236), &spec(params())).is_err());
        let mut p = params();
        p[0].required = false;
        assert!(matches!(
            admission_policy("ignite", &spec(p)),
            Err(Error::Template(_))
        ));
    }

    #[test]
    fn every_expression_is_ascii_and_single_line() {
        let mut p = params();
        p[1].pattern = Some("[\u{e9}\u{1f600}]'?.*".into());
        p[1].default = Some(json!("\u{e9}"));
        let out = admission_policy("ignite", &spec(p)).unwrap();
        for (e, m) in expressions(&out.objects) {
            assert!(e.is_ascii() && !e.contains('\n'), "{e}");
            assert!(m.is_ascii() && !m.contains('\n'), "{m}");
        }
    }

    #[test]
    fn both_objects_carry_the_digest_of_the_pair_as_generated() {
        let out = admission_policy("ignite", &spec(params())).unwrap();
        assert_eq!(out.digest.len(), 64);
        assert!(
            out.digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        let mut bare = out.objects.clone();
        for object in bare.as_array_mut().unwrap() {
            let annotations = object["metadata"]
                .as_object_mut()
                .unwrap()
                .remove("annotations")
                .unwrap();
            assert_eq!(annotations, json!({ POLICY_DIGEST_ANNOTATION: out.digest }));
        }
        assert_eq!(
            out.digest,
            hex::encode(Sha256::digest(bare.to_string().as_bytes()))
        );
    }

    #[test]
    fn the_digest_follows_the_version_the_parameters_and_the_name() {
        let base = admission_policy("ignite", &spec(params())).unwrap().digest;
        assert_eq!(
            admission_policy("ignite", &spec(params())).unwrap().digest,
            base,
            "deterministic"
        );
        let mut s = spec(params());
        s.version = "2.17.1".into();
        assert_ne!(admission_policy("ignite", &s).unwrap().digest, base);
        let mut p = params();
        p[0].maximum = Some(4096);
        assert_ne!(admission_policy("ignite", &spec(p)).unwrap().digest, base);
        assert_ne!(
            admission_policy("ignite2", &spec(params())).unwrap().digest,
            base
        );
    }

    #[test]
    fn template_names_that_can_carry_a_policy() {
        assert_eq!(policy_name("ignite"), "quartier-template-ignite");
        assert!(template_name_ok("apache-ignite"));
        assert!(template_name_ok(&"a".repeat(63)));
        let longest = format!("{0}.{0}.{0}.{1}", "a".repeat(63), "a".repeat(43));
        assert_eq!(longest.len(), 235);
        assert!(template_name_ok(&longest));
        assert!(!template_name_ok(&format!("{longest}a")));
        for bad in [
            "",
            "Ignite",
            "../secrets",
            "a/b",
            "a b",
            "a%2f",
            &"a".repeat(236),
        ] {
            assert!(!template_name_ok(bad), "{bad}");
        }
    }
}
