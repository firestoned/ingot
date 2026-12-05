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

use quartier_api::ParameterSpec;

use crate::Error;
use crate::check::{self, Kind, Param};
use crate::rules::{FORBIDDEN_CLASS, Rule, Violation};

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
    let validations: Vec<_> = checks(&compiled.params)
        .iter()
        .map(|c| validation(&c.expression, &c.message))
        .collect();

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

// ----- Cost (ADR-0013) ------------------------------------------------------------

/// Kubernetes' runtime limit on one CEL expression of a `ValidatingAdmissionPolicy`
/// (`k8s.io/apiserver` `celconfig.PerCallLimit`); past it the expression errors and the
/// policy, failing closed, denies.
const API_SERVER_EXPRESSION_LIMIT: u64 = 1_000_000;

/// Kubernetes' runtime budget for one evaluation of a whole policy
/// (`celconfig.RuntimeCELCostBudget`).
const API_SERVER_POLICY_BUDGET: u64 = 10_000_000;

/// The most one generated expression may cost for a valid instance: half the API
/// server's limit, so a template the check accepts never meets it, whatever the cost
/// model leaves out.
pub const MAX_EXPRESSION_COST: u64 = API_SERVER_EXPRESSION_LIMIT / 2;

/// The most a whole generated policy may cost for a valid instance: half the API
/// server's budget.
pub const MAX_POLICY_COST: u64 = API_SERVER_POLICY_BUDGET / 2;

/// The most bytes of expressions and messages a policy may carry. `kubectl apply` copies
/// the object into an annotation capped at 256 KiB; half of that leaves room for the
/// rest of the object.
pub const MAX_POLICY_TEXT: usize = 128 * 1024;

/// The label a violation of the whole policy carries in place of a parameter name.
pub(crate) const TEMPLATE_LABEL: &str = "(template)";

/// Charged once per expression for what the model does not count one by one: variable
/// and map lookups, `type()`, `in` on the values map, comparisons and logic.
const EXPRESSION_OVERHEAD: u64 = 100;

/// Charged once per list element for `type(e) == ...` and the `&&` joining its checks.
const ELEMENT_OVERHEAD: u64 = 10;

/// The longest parameter name (`^[a-z][a-zA-Z0-9]{0,62}$`).
const MAX_NAME_LEN: u64 = 63;

/// The worst-case cost of a template's admission policy for an instance whose values
/// pass validation, counted as the API server counts CEL (cel-go's cost model: walking a
/// string of `n` characters costs `ceil(0.1 * (n + 1))`, and `matches` multiplies that by
/// `ceil(0.25 * pattern length)`). Lengths are counted in bytes, never fewer than the
/// characters CEL counts, so the figures are upper bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyCost {
    /// The costliest single expression.
    pub max_expression: u64,
    /// Every expression, the policy's variable and its match condition together.
    pub total: u64,
    /// The bytes of every expression and message.
    pub text_bytes: usize,
}

/// The worst-case cost of the admission policy for `parameters`. A template the check
/// refuses, for its cost or anything else, has none.
pub fn policy_cost(parameters: &[ParameterSpec]) -> Result<PolicyCost, Error> {
    let compiled = check::compile(parameters)?;
    Ok(cost_of(&checks(&compiled.params)))
}

fn cost_of(checks: &[Check]) -> PolicyCost {
    PolicyCost {
        max_expression: checks.iter().map(|c| c.cost).max().unwrap_or(0),
        // The `values` variable and the match condition on the template's name and
        // version (two strings of at most 253 bytes).
        total: checks.iter().map(|c| c.cost).sum::<u64>() + 2 * EXPRESSION_OVERHEAD + 2 * walk(253),
        text_bytes: checks
            .iter()
            .map(|c| c.expression.len() + c.message.len())
            .sum(),
    }
}

/// The violations of the cost and size bounds, for parameters that passed every other
/// check: [`Rule::ExpressionTooCostly`] on each parameter with an expression over
/// [`MAX_EXPRESSION_COST`], and [`Rule::PolicyTooCostly`] or [`Rule::PolicyTooLarge`] on
/// the template.
pub(crate) fn bound_violations(params: &[Param]) -> Vec<Violation> {
    let checks = checks(params);
    let mut out: Vec<Violation> = Vec::new();
    for c in &checks {
        if c.cost > MAX_EXPRESSION_COST
            && let Some(p) = &c.parameter
            && !out.iter().any(|v| &v.parameter == p)
        {
            out.push(Violation {
                parameter: p.clone(),
                rule: Rule::ExpressionTooCostly,
            });
        }
    }
    let cost = cost_of(&checks);
    let template = |rule| Violation {
        parameter: TEMPLATE_LABEL.to_owned(),
        rule,
    };
    if cost.total > MAX_POLICY_COST {
        out.push(template(Rule::PolicyTooCostly));
    }
    if cost.text_bytes > MAX_POLICY_TEXT {
        out.push(template(Rule::PolicyTooLarge));
    }
    out
}

/// Walking a string of at most `len` characters: `ceil(0.1 * (len + 1))`.
fn walk(len: u64) -> u64 {
    (len + 1).div_ceil(10)
}

/// `matches` on a string of at most `len` characters against a pattern of
/// `pattern_len`: the walk times `ceil(0.25 * pattern_len)`.
fn matches_cost(len: u64, pattern_len: usize) -> u64 {
    walk(len) * (pattern_len as u64).div_ceil(4)
}

/// One generated validation, and the most it can cost for a valid instance.
pub(crate) struct Check {
    expression: String,
    message: String,
    cost: u64,
    /// The parameter it checks; `None` for the template-wide unknown-keys check.
    parameter: Option<String>,
}

/// Every validation of the policy, in order: unknown keys first, then each parameter's.
pub(crate) fn checks(params: &[Param]) -> Vec<Check> {
    let names: Vec<String> = params.iter().map(|p| cel_string(&p.spec.name)).collect();
    let n = params.len() as u64;
    let mut out = vec![Check {
        expression: format!("{VALUES}.all(k, k in [{}])", names.join(", ")),
        message: "values: only the template's parameters may be set".to_owned(),
        // A valid instance sets at most `n` keys; each is compared with `n` names, in a
        // list built again for each key.
        cost: EXPRESSION_OVERHEAD + n * (n * (walk(MAX_NAME_LEN) + 2) + 1),
        parameter: None,
    }];
    for param in params {
        out.extend(
            param_rules(
                &param.spec.name,
                &param.kind,
                param.spec.required,
                param.spec.default.as_ref().filter(|_| param.spec.locked),
            )
            .into_iter()
            .map(|(expression, message, cost)| Check {
                expression,
                message,
                cost,
                parameter: Some(param.spec.name.clone()),
            }),
        );
    }
    out
}

/// One CEL validation with a fixed message (never a `messageExpression`: a message must
/// not echo the value).
fn validation(expression: &str, message: &str) -> serde_json::Value {
    json!({ "expression": expression, "message": message, "reason": "Invalid" })
}

/// The validations for one parameter: expression, message and worst-case cost.
fn param_rules(
    name: &str,
    kind: &Kind,
    required: bool,
    locked_default: Option<&serde_json::Value>,
) -> Vec<(String, String, u64)> {
    let key = cel_string(name);
    let x = format!("{VALUES}[{key}]");
    let absent = format!("!({key} in {VALUES})");
    let msg = |rule: &str| format!("parameter {name}: {rule}");
    let mut out = Vec::new();

    if required {
        out.push((
            format!("{key} in {VALUES}"),
            msg("required"),
            EXPRESSION_OVERHEAD,
        ));
    }
    let (type_name, type_desc) = cel_type(kind);
    out.push((
        format!("{absent} || type({x}) == {type_name}"),
        msg(&format!("must be {type_desc}")),
        EXPRESSION_OVERHEAD,
    ));
    let typed_or_absent = format!("{absent} || type({x}) != {type_name}");

    if let Kind::List { max_items, items } = kind {
        out.push((
            format!("{typed_or_absent} || size({x}) <= {max_items}"),
            msg(&format!("at most {max_items} elements")),
            EXPRESSION_OVERHEAD,
        ));
        let (elem_type, elem_desc) = cel_type(items);
        let mut each = vec![format!("type(e) == {elem_type}")];
        let mut element_cost = ELEMENT_OVERHEAD;
        for (c, _, cost) in constraints(items, "e") {
            each.push(c);
            element_cost += cost;
        }
        out.push((
            format!(
                "{typed_or_absent} || size({x}) > {max_items} || {x}.all(e, {})",
                each.join(" && ")
            ),
            msg(&format!(
                "every element must be {elem_desc} within the parameter's rules"
            )),
            EXPRESSION_OVERHEAD + *max_items as u64 * element_cost,
        ));
    } else {
        for (c, desc, cost) in constraints(kind, &x) {
            out.push((
                format!("{typed_or_absent} || ({c})"),
                msg(&desc),
                EXPRESSION_OVERHEAD + cost,
            ));
        }
    }

    if let Some(default) = locked_default {
        // Equality with the literal walks it once per side, plus one step per element.
        let literal = cel_literal(default);
        let elements = default.as_array().map_or(0, Vec::len) as u64;
        out.push((
            format!("{absent} || (type({x}) == {type_name} && {x} == {literal})"),
            msg("locked; only the default is accepted"),
            EXPRESSION_OVERHEAD + 2 * walk(literal.len() as u64) + elements,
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
/// description and its worst-case cost for a valid value. A list's own constraints are
/// built by [`param_rules`].
fn constraints(kind: &Kind, v: &str) -> Vec<(String, String, u64)> {
    let mut out = Vec::new();
    match kind {
        Kind::Bool | Kind::List { .. } => {}
        Kind::Int { min, max } => {
            if let Some(min) = min {
                out.push((
                    format!("{v} >= {}", cel_int(*min)),
                    format!("at least {min}"),
                    1,
                ));
            }
            if let Some(max) = max {
                out.push((
                    format!("{v} <= {}", cel_int(*max)),
                    format!("at most {max}"),
                    1,
                ));
            }
        }
        Kind::Enum(values) => {
            let list: Vec<String> = values.iter().map(|s| cel_string(s)).collect();
            // The list is built, then a valid value (no longer than the longest allowed
            // one) is compared with each element.
            let longest = values.iter().map(String::len).max().unwrap_or(0) as u64;
            let n = values.len() as u64;
            out.push((
                format!("{v} in [{}]", list.join(", ")),
                "one of the allowed values".to_owned(),
                n * (walk(longest) + 2),
            ));
        }
        Kind::String { max_len, pattern } => {
            let len = *max_len as u64;
            out.push((
                format!("size(bytes({v})) <= {max_len}"),
                format!("at most {max_len} bytes"),
                walk(len) + 2,
            ));
            out.push((
                format!("!{v}.matches({})", cel_string(FORBIDDEN_CLASS)),
                "no control, line-separator or bidirectional-override characters".to_owned(),
                matches_cost(len, FORBIDDEN_CLASS.len()),
            ));
            if let Some(re) = pattern {
                // The compiled regex's source is already `^(?:pattern)$`.
                out.push((
                    format!("{v}.matches({})", cel_string(re.as_str())),
                    "must match the template's pattern".to_owned(),
                    matches_cost(len, re.as_str().len()),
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

    /// A pattern of exactly `len` bytes that every lowercase string matches.
    fn long_pattern(len: usize) -> String {
        let mut p = "[a-z]*|".to_owned();
        p.push_str(&"b".repeat(len - p.len()));
        p
    }

    fn string_param(name: &str, max_length: u32, pattern: Option<String>) -> ParameterSpec {
        ParameterSpec {
            name: name.into(),
            type_: ParameterType::String,
            max_length: Some(max_length),
            pattern,
            required: true,
            ..ParameterSpec::default()
        }
    }

    fn list_param(name: &str, max_items: u32, max_length: u32, pattern: String) -> ParameterSpec {
        ParameterSpec {
            name: name.into(),
            type_: ParameterType::List,
            items: Some(ParameterType::String),
            max_items: Some(max_items),
            max_length: Some(max_length),
            pattern: Some(pattern),
            required: true,
            ..ParameterSpec::default()
        }
    }

    fn rules_for(result: Result<(), Error>, parameter: &str) -> Vec<Rule> {
        result
            .unwrap_err()
            .violations()
            .iter()
            .filter(|v| v.parameter == parameter)
            .map(|v| v.rule.clone())
            .collect()
    }

    /// Every template that a Kubernetes 1.36 API server (kind) could not evaluate for its
    /// largest valid instance, measured 2026-12-05, is refused by the template check. The
    /// API server failed each with "actual cost limit exceeded" (one expression over
    /// 1,000,000) or "running out of cost budget" (the policy over 10,000,000).
    #[test]
    fn templates_the_api_server_cannot_evaluate_are_refused() {
        let pat = long_pattern(1024);
        // A 40,000-byte string with a 1 KiB pattern (38,500 was admitted).
        assert_eq!(
            rules_for(
                crate::check_template(&[string_param("v", 40_000, Some(pat.clone()))]),
                "v"
            ),
            vec![Rule::ExpressionTooCostly]
        );
        // A 768 KiB string with no pattern: the forbidden-character match alone.
        assert_eq!(
            rules_for(
                crate::check_template(&[string_param("v", 786_432, None)]),
                "v"
            ),
            vec![Rule::ExpressionTooCostly]
        );
        // 64 elements of 1 KiB, each matched against a 1 KiB pattern in one expression.
        assert_eq!(
            rules_for(
                crate::check_template(&[list_param("v", 64, 1024, pat.clone())]),
                "v"
            ),
            vec![Rule::ExpressionTooCostly]
        );
        // 90 strings of 4 KiB with 1 KiB patterns: each fits, the policy does not.
        let many: Vec<_> = (0..90)
            .map(|i| string_param(&format!("v{i}"), 4096, Some(pat.clone())))
            .collect();
        assert!(
            rules_for(crate::check_template(&many), TEMPLATE_LABEL)
                .contains(&Rule::PolicyTooCostly)
        );
    }

    /// The bound is half of each API server limit: a template that fits it is accepted,
    /// and the same shape past it is refused.
    #[test]
    fn the_bound_is_half_of_each_limit() {
        let pat = long_pattern(1024);
        let one = |len| [string_param("v", len, Some(pat.clone()))];
        let fits = policy_cost(&one(19_359)).unwrap();
        assert!(fits.max_expression <= MAX_EXPRESSION_COST);
        assert!(fits.max_expression > MAX_EXPRESSION_COST * 99 / 100);
        assert!(crate::check_template(&one(19_400)).is_err());

        let many = |n: usize| -> Vec<ParameterSpec> {
            (0..n)
                .map(|i| string_param(&format!("v{i}"), 4096, Some(pat.clone())))
                .collect()
        };
        let fits = policy_cost(&many(43)).unwrap();
        assert!(fits.total <= MAX_POLICY_COST && fits.total > MAX_POLICY_COST * 95 / 100);
        assert_eq!(
            rules_for(crate::check_template(&many(44)), TEMPLATE_LABEL),
            vec![Rule::PolicyTooCostly]
        );
    }

    /// A policy too long for `kubectl apply` (its last-applied annotation is capped at
    /// 256 KiB) is refused even when it is cheap to evaluate.
    #[test]
    fn a_policy_too_long_to_apply_is_refused() {
        let enums: Vec<_> = (0..64)
            .map(|i| ParameterSpec {
                name: format!("e{i}"),
                type_: ParameterType::Enum,
                values: (0..64).map(|j| format!("{j:060}")).collect(),
                required: true,
                ..ParameterSpec::default()
            })
            .collect();
        assert_eq!(
            rules_for(crate::check_template(&enums), TEMPLATE_LABEL),
            vec![Rule::PolicyTooLarge]
        );
        assert!(crate::check_template(&enums[..8]).is_ok());
    }

    /// The cost covers every validation the policy carries, and the text bound counts
    /// exactly the expressions and messages generated.
    #[test]
    fn the_cost_follows_the_generated_policy() {
        let cost = policy_cost(&params()).unwrap();
        let out = admission_policy("ignite", &spec(params())).unwrap();
        let exprs = expressions(&out.objects);
        assert_eq!(
            cost.text_bytes,
            exprs.iter().map(|(e, m)| e.len() + m.len()).sum::<usize>()
        );
        assert!(cost.max_expression < cost.total);
        assert!(cost.total < MAX_POLICY_COST / 100, "{cost:?}");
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
