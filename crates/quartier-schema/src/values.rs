// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The value check: an instance's JSON values against compiled parameter rules.

use std::collections::BTreeMap;

use crate::check::{Compiled, Kind};
use crate::rules::{Rule, Violation, forbidden_char, valid_name};
use crate::{Error, Value, Violations};

/// Checks one JSON value against `kind`, returning it typed or every rule it broke.
/// Never coerces: `"1"` is not an `Int`, nor is `1.0`, nor an integer outside `i64`.
pub(crate) fn check_value(kind: &Kind, value: &serde_json::Value) -> Result<Value, Vec<Rule>> {
    match kind {
        Kind::Bool => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| vec![Rule::WrongType("a boolean")]),
        Kind::Int { min, max } => {
            // `as_i64` is `None` for a float and for an integer above `i64::MAX`.
            let Some(i) = value.as_i64() else {
                return Err(vec![Rule::WrongType("an integer")]);
            };
            if min.is_some_and(|min| i < min) {
                Err(vec![Rule::BelowMinimum])
            } else if max.is_some_and(|max| i > max) {
                Err(vec![Rule::AboveMaximum])
            } else {
                Ok(Value::Int(i))
            }
        }
        Kind::Enum(allowed) => {
            let Some(s) = value.as_str() else {
                return Err(vec![Rule::WrongType("a string")]);
            };
            if allowed.iter().any(|a| a == s) {
                Ok(Value::String(s.to_owned()))
            } else {
                Err(vec![Rule::NotAllowed])
            }
        }
        Kind::String { max_len, pattern } => {
            let Some(s) = value.as_str() else {
                return Err(vec![Rule::WrongType("a string")]);
            };
            if s.len() > *max_len {
                Err(vec![Rule::TooLong])
            } else if s.chars().any(forbidden_char) {
                Err(vec![Rule::ControlCharacter])
            } else if pattern.as_ref().is_some_and(|re| !re.is_match(s)) {
                Err(vec![Rule::PatternMismatch])
            } else {
                Ok(Value::String(s.to_owned()))
            }
        }
        Kind::List { max_items, items } => {
            let Some(elements) = value.as_array() else {
                return Err(vec![Rule::WrongType("a list")]);
            };
            if elements.len() > *max_items {
                return Err(vec![Rule::TooManyItems]);
            }
            let mut out = Vec::with_capacity(elements.len());
            let mut errs = Vec::new();
            for (index, element) in elements.iter().enumerate() {
                match check_value(items, element) {
                    Ok(v) => out.push(v),
                    Err(rules) => errs.extend(rules.into_iter().map(|rule| Rule::Element {
                        index,
                        rule: Box::new(rule),
                    })),
                }
            }
            if errs.is_empty() {
                Ok(Value::List(out))
            } else {
                Err(errs)
            }
        }
    }
}

/// Validates every value, filling omitted ones from defaults; collects every violation.
pub(crate) fn validate(
    compiled: &Compiled,
    values: &BTreeMap<String, serde_json::Value>,
) -> Result<BTreeMap<String, Value>, Error> {
    let mut violations = Vec::new();
    let mut out = BTreeMap::new();

    for key in values.keys().filter(|k| !compiled.declares(k)) {
        // The key is customer data: print it only when it is a harmless identifier.
        let parameter = if valid_name(key) {
            key.clone()
        } else {
            "(unprintable key)".to_owned()
        };
        violations.push(Violation {
            parameter,
            rule: Rule::UnknownParameter,
        });
    }

    for param in &compiled.params {
        let spec = &param.spec;
        let mut fail = |rule| {
            violations.push(Violation {
                parameter: spec.name.clone(),
                rule,
            });
        };
        let chosen = match (values.get(&spec.name), &spec.default) {
            (Some(v), Some(default)) if spec.locked && v != default => {
                fail(Rule::Locked);
                continue;
            }
            (Some(v), _) => v,
            (None, Some(default)) => default,
            (None, None) => {
                fail(Rule::Missing);
                continue;
            }
        };
        match check_value(&param.kind, chosen) {
            Ok(v) => {
                out.insert(spec.name.clone(), v);
            }
            Err(rules) => rules.into_iter().for_each(&mut fail),
        }
    }

    if violations.is_empty() {
        Ok(out)
    } else {
        Err(Error::Values(Violations(violations)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;
    use quartier_api::{ParameterSpec, ParameterType};
    use serde_json::json;

    use crate::{Error, Rule, Value, validate};

    fn params() -> Vec<ParameterSpec> {
        vec![
            ParameterSpec {
                name: "enabled".into(),
                type_: ParameterType::Bool,
                default: Some(json!(false)),
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "heapMb".into(),
                type_: ParameterType::Int,
                minimum: Some(256),
                maximum: Some(8192),
                required: true,
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "mode".into(),
                type_: ParameterType::Enum,
                values: vec!["fast".into(), "safe".into()],
                default: Some(json!("safe")),
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "cluster".into(),
                type_: ParameterType::String,
                max_length: Some(16),
                pattern: Some("[a-z][a-z0-9-]*".into()),
                default: Some(json!("main")),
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
                name: "tags".into(),
                type_: ParameterType::List,
                items: Some(ParameterType::String),
                max_items: Some(3),
                max_length: Some(8),
                pattern: Some("[a-z]+".into()),
                default: Some(json!([])),
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "note".into(),
                type_: ParameterType::String,
                max_length: Some(1024),
                pattern: Some("(?s).*".into()),
                default: Some(json!("")),
                ..ParameterSpec::default()
            },
        ]
    }

    fn values(v: serde_json::Value) -> BTreeMap<String, serde_json::Value> {
        serde_json::from_value(v).unwrap()
    }

    fn refused(v: serde_json::Value) -> Vec<(String, Rule)> {
        match validate(&params(), &values(v)) {
            Ok(_) => Vec::new(),
            Err(e) => e
                .violations()
                .iter()
                .map(|v| (v.parameter.clone(), v.rule.clone()))
                .collect(),
        }
    }

    fn r(p: &str, rule: Rule) -> (String, Rule) {
        (p.to_owned(), rule)
    }

    #[test]
    fn defaults_fill_omitted_values() {
        let v = validate(&params(), &values(json!({"heapMb": 512}))).unwrap();
        assert_eq!(v.get_int("heapMb"), Some(512));
        assert_eq!(v.get_bool("enabled"), Some(false));
        assert_eq!(v.get_str("mode"), Some("safe"));
        assert_eq!(v.get_str("cluster"), Some("main"));
        assert_eq!(v.get_int("port"), Some(10800));
        assert_eq!(v.get_list("tags"), Some(&[][..]));
        assert_eq!(v.iter().count(), params().len());
        assert_eq!(v.get("nope"), None);
    }

    #[test]
    fn supplied_values_are_typed() {
        let v = validate(
            &params(),
            &values(json!({
                "heapMb": 8192, "enabled": true, "mode": "fast", "cluster": "a-1",
                "port": 10800, "tags": ["x", "yz"]
            })),
        )
        .unwrap();
        assert_eq!(v.get_bool("enabled"), Some(true));
        assert_eq!(
            v.get("tags"),
            Some(&Value::List(vec![
                Value::String("x".into()),
                Value::String("yz".into())
            ]))
        );
    }

    #[test]
    fn unknown_and_missing_collected_together() {
        assert_eq!(
            refused(json!({"bogus": 1, "bad key\u{202e}": 2})),
            vec![
                r("(unprintable key)", Rule::UnknownParameter),
                r("bogus", Rule::UnknownParameter),
                r("heapMb", Rule::Missing),
            ]
        );
    }

    #[test]
    fn locked_accepts_only_its_default() {
        assert_eq!(refused(json!({"heapMb": 512, "port": 10800})), vec![]);
        assert_eq!(
            refused(json!({"heapMb": 512, "port": 22})),
            vec![r("port", Rule::Locked)]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "port": 10800.0})),
            vec![r("port", Rule::Locked)]
        );
    }

    #[test]
    fn no_coercion() {
        for bad in [
            json!("512"),
            json!(512.0),
            json!(true),
            json!(null),
            json!([512]),
        ] {
            assert_eq!(
                refused(json!({ "heapMb": bad })),
                vec![r("heapMb", Rule::WrongType("an integer"))]
            );
        }
        assert_eq!(
            refused(json!({"heapMb": u64::MAX})),
            vec![r("heapMb", Rule::WrongType("an integer"))]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "enabled": "true", "mode": 1, "tags": "a"})),
            vec![
                r("enabled", Rule::WrongType("a boolean")),
                r("mode", Rule::WrongType("a string")),
                r("tags", Rule::WrongType("a list")),
            ]
        );
    }

    #[test]
    fn bounds_enum_length_pattern() {
        assert_eq!(
            refused(json!({"heapMb": 255})),
            vec![r("heapMb", Rule::BelowMinimum)]
        );
        assert_eq!(
            refused(json!({"heapMb": 8193})),
            vec![r("heapMb", Rule::AboveMaximum)]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "mode": "FAST"})),
            vec![r("mode", Rule::NotAllowed)]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "cluster": "a".repeat(17)})),
            vec![r("cluster", Rule::TooLong)]
        );
        // maxLength counts bytes: 8 two-byte characters are 16 bytes.
        assert_eq!(
            refused(json!({"heapMb": 512, "note": "\u{e9}".repeat(512)})),
            vec![]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "note": "\u{e9}".repeat(513)})),
            vec![r("note", Rule::TooLong)]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "cluster": "Main"})),
            vec![r("cluster", Rule::PatternMismatch)]
        );
        // Anchored: a matching prefix is not a match.
        assert_eq!(
            refused(json!({"heapMb": 512, "cluster": "main;"})),
            vec![r("cluster", Rule::PatternMismatch)]
        );
    }

    #[test]
    fn control_characters_refused_before_the_pattern() {
        for s in [
            "a\nb",
            "a\0",
            "\t",
            "\u{7f}",
            "\u{85}",
            "a\u{2028}",
            "\u{202e}x",
            "\u{2066}",
        ] {
            assert_eq!(
                refused(json!({"heapMb": 512, "note": s})),
                vec![r("note", Rule::ControlCharacter)],
                "{s:?}"
            );
        }
    }

    #[test]
    fn list_rules() {
        assert_eq!(
            refused(json!({"heapMb": 512, "tags": ["a", "b", "c", "d"]})),
            vec![r("tags", Rule::TooManyItems)]
        );
        assert_eq!(
            refused(json!({"heapMb": 512, "tags": ["a", 1, "B", "abcdefghi"]})),
            vec![r("tags", Rule::TooManyItems)]
        );
        let el = |index, rule| Rule::Element {
            index,
            rule: Box::new(rule),
        };
        assert_eq!(
            refused(json!({"heapMb": 512, "tags": [1, "B", "abcdefghi"]})),
            vec![
                r("tags", el(0, Rule::WrongType("a string"))),
                r("tags", el(1, Rule::PatternMismatch)),
                r("tags", el(2, Rule::TooLong)),
            ]
        );
    }

    #[test]
    fn messages_never_echo_the_value() {
        let secret = "SECRETVALUE";
        let err = validate(
            &params(),
            &values(json!({
                "heapMb": secret, "mode": secret, "cluster": secret, "tags": [secret],
                "note": format!("{secret}\n"), "port": secret
            })),
        )
        .unwrap_err();
        assert!(matches!(err, Error::Values(_)));
        assert!(!err.to_string().contains(secret), "{err}");
        assert_eq!(err.violations().len(), 6);
    }

    #[test]
    fn schema_validates_like_validate() {
        let schema = crate::Schema::new(&params()).unwrap();
        for v in [json!({"heapMb": 512}), json!({"heapMb": "x", "bogus": 1})] {
            assert_eq!(
                schema.validate(&values(v.clone())),
                validate(&params(), &values(v))
            );
        }
        assert!(crate::Schema::new(&[ParameterSpec::default()]).is_err());
    }

    #[test]
    fn invalid_template_validates_nothing() {
        let mut p = params();
        p[0].locked = true;
        p[0].default = None;
        assert!(matches!(
            validate(&p, &BTreeMap::new()),
            Err(Error::Template(_))
        ));
    }

    #[test]
    fn injection_corpus() {
        // A permissive pattern: only the control-character rule stands between these
        // values and the renderer, so every entry with such a character must be refused
        // and every other entry accepted byte for byte.
        for entry in quartier_testkit::injection::CORPUS {
            let result = validate(
                &params(),
                &values(json!({"heapMb": 512, "note": entry.value})),
            );
            let hostile = entry.value.chars().any(super::forbidden_char);
            match result {
                Ok(v) => {
                    assert!(!hostile, "{} accepted", entry.class);
                    assert_eq!(v.get_str("note"), Some(entry.value), "{}", entry.class);
                }
                Err(e) => {
                    assert!(
                        hostile || entry.value.len() > 1024,
                        "{} refused: {e}",
                        entry.class
                    );
                    assert!(entry.value.len() < 4 || !e.to_string().contains(entry.value));
                }
            }
        }
        // The corpus must exercise the rule at all.
        assert!(
            quartier_testkit::injection::CORPUS
                .iter()
                .any(|e| e.value.contains('\0') || e.value.contains('\n'))
        );
    }

    fn json_value() -> impl Strategy<Value = serde_json::Value> {
        let leaf = prop_oneof![
            Just(serde_json::Value::Null),
            any::<bool>().prop_map(serde_json::Value::Bool),
            any::<i64>().prop_map(|i| json!(i)),
            any::<u64>().prop_map(|i| json!(i)),
            any::<f64>().prop_map(|f| json!(f)),
            (0_i64..10_000).prop_map(|i| json!(i)),
            any::<String>().prop_map(serde_json::Value::String),
            "[a-z]{0,10}".prop_map(serde_json::Value::String),
            prop_oneof![Just("fast"), Just("safe")].prop_map(|s| json!(s)),
        ];
        leaf.prop_recursive(2, 16, 5, |inner| {
            prop::collection::vec(inner, 0..5).prop_map(serde_json::Value::Array)
        })
    }

    fn key() -> impl Strategy<Value = String> {
        prop_oneof![
            prop_oneof![
                Just("enabled"),
                Just("heapMb"),
                Just("mode"),
                Just("cluster"),
                Just("port"),
                Just("tags"),
                Just("note"),
            ]
            .prop_map(str::to_owned),
            any::<String>(),
        ]
    }

    /// Re-checks every rule independently of the validator.
    fn satisfies_rules(input: &BTreeMap<String, serde_json::Value>, v: &crate::Validated) {
        let params = params();
        for k in input.keys() {
            assert!(params.iter().any(|p| &p.name == k), "unknown key accepted");
        }
        let ok_str = |s: &str, max: usize, re: &str| {
            s.len() <= max
                && !s.chars().any(super::forbidden_char)
                && regex::Regex::new(&format!("^(?:{re})$"))
                    .unwrap()
                    .is_match(s)
        };
        for p in &params {
            let got = v.get(&p.name).expect("every parameter filled");
            if p.required {
                assert!(input.contains_key(&p.name));
            }
            if p.locked {
                assert_eq!(got, &Value::Int(10800));
            }
            match p.name.as_str() {
                "enabled" => assert!(got.as_bool().is_some()),
                "heapMb" => assert!((256..=8192).contains(&got.as_int().unwrap())),
                "mode" => assert!(["fast", "safe"].contains(&got.as_str().unwrap())),
                "cluster" => assert!(ok_str(got.as_str().unwrap(), 16, "[a-z][a-z0-9-]*")),
                "note" => assert!(ok_str(got.as_str().unwrap(), 1024, "(?s).*")),
                "port" => {}
                "tags" => {
                    let l = got.as_list().unwrap();
                    assert!(l.len() <= 3);
                    assert!(l.iter().all(|e| ok_str(e.as_str().unwrap(), 8, "[a-z]+")));
                }
                other => panic!("unexpected {other}"),
            }
            if let Some(raw) = input.get(&p.name) {
                // No coercion: the typed value round-trips to exactly the input.
                assert_eq!(&to_json(got), raw);
            }
        }
    }

    fn to_json(v: &Value) -> serde_json::Value {
        match v {
            Value::Bool(b) => json!(b),
            Value::Int(i) => json!(i),
            Value::String(s) => json!(s),
            Value::List(l) => serde_json::Value::Array(l.iter().map(to_json).collect()),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn accepted_values_satisfy_every_rule(
            input in prop::collection::btree_map(key(), json_value(), 0..8)
        ) {
            if let Ok(v) = validate(&params(), &input) {
                satisfies_rules(&input, &v);
            }
        }

    }

    proptest! {
        // Ten validations per case, each compiling the template's patterns.
        #![proptest_config(ProptestConfig::with_cases(256))]

        #[test]
        fn arbitrary_strings_never_panic(s in any::<String>()) {
            for k in ["cluster", "note", "mode", "heapMb", "tags"] {
                let _ = validate(&params(), &values(json!({"heapMb": 512, k: s.clone()})));
                let _ = validate(&params(), &values(json!({"heapMb": 512, k: [s.clone()]})));
            }
        }

        #[test]
        fn unknown_keys_always_refused(
            k in any::<String>(),
            v in json_value(),
        ) {
            prop_assume!(!params().iter().any(|p| p.name == k));
            let err = validate(&params(), &values(json!({"heapMb": 512, (k.clone()): v})))
                .unwrap_err();
            let expected = if super::valid_name(&k) { k.as_str() } else { "(unprintable key)" };
            prop_assert!(err
                .violations()
                .iter()
                .any(|v| v.rule == Rule::UnknownParameter && v.parameter == expected));
        }

        #[test]
        fn forbidden_characters_always_refused(
            prefix in "[a-z]{0,5}",
            c in prop::sample::select(vec![
                '\0', '\n', '\r', '\t', '\u{1b}', '\u{7f}', '\u{80}', '\u{9f}',
                '\u{2028}', '\u{2029}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}'
            ]),
            suffix in "[a-z]{0,5}",
        ) {
            let s = format!("{prefix}{c}{suffix}");
            prop_assert_eq!(
                refused(json!({"heapMb": 512, "note": s})),
                vec![r("note", Rule::ControlCharacter)]
            );
        }
    }
}
