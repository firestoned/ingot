// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The template check: turns a parameter list into compiled rules, or refuses it.

use std::collections::BTreeSet;

use quartier_api::{ParameterSpec, ParameterType};
use regex::{Regex, RegexBuilder};

use crate::rules::{Rule, Violation, forbidden_char, valid_name};
use crate::{Error, Violations, values};

/// The longest pattern accepted, in bytes.
pub(crate) const MAX_PATTERN_LEN: usize = 1024;

/// The compiled-program size limit for a pattern, in bytes. The `regex` crate matches in
/// linear time; this bounds the memory a template's pattern can claim.
pub(crate) const PATTERN_SIZE_LIMIT: usize = 1 << 20;

/// The rules for one value (a scalar, or a list's elements).
#[derive(Clone, Debug)]
pub(crate) enum Kind {
    /// `true` or `false`.
    Bool,
    /// An integer within the inclusive bounds.
    Int { min: Option<i64>, max: Option<i64> },
    /// One of the strings.
    Enum(Vec<String>),
    /// A string of at most `max_len` bytes, matching the anchored pattern when there is one.
    String {
        max_len: usize,
        pattern: Option<Regex>,
    },
    /// At most `max_items` elements, each following `items`.
    List { max_items: usize, items: Box<Kind> },
}

/// One checked parameter.
#[derive(Debug)]
pub(crate) struct Param {
    pub spec: ParameterSpec,
    pub kind: Kind,
}

/// A parameter list that passed [`compile`].
#[derive(Debug)]
pub(crate) struct Compiled {
    pub params: Vec<Param>,
}

impl Compiled {
    /// Whether the template declares `name`.
    pub fn declares(&self, name: &str) -> bool {
        self.params.iter().any(|p| p.spec.name == name)
    }
}

/// Checks every parameter, collecting every violation.
pub(crate) fn compile(parameters: &[ParameterSpec]) -> Result<Compiled, Error> {
    let mut violations = Vec::new();
    let mut params = Vec::with_capacity(parameters.len());
    let mut seen = BTreeSet::new();

    for (index, spec) in parameters.iter().enumerate() {
        let label = if valid_name(&spec.name) {
            spec.name.clone()
        } else {
            format!("parameters[{index}]")
        };
        let mut rules = Vec::new();
        if !valid_name(&spec.name) {
            rules.push(Rule::InvalidName);
        } else if !seen.insert(spec.name.as_str()) {
            rules.push(Rule::DuplicateName);
        }

        let kind = kind(spec, &mut rules);
        default_rules(spec, &mut rules);

        if let (Some(kind), true) = (kind, rules.is_empty()) {
            if let Some(default) = &spec.default
                && let Err(errs) = values::check_value(&kind, default)
            {
                rules.extend(errs.into_iter().map(|r| Rule::InvalidDefault(Box::new(r))));
            }
            if rules.is_empty() {
                params.push(Param {
                    spec: spec.clone(),
                    kind,
                });
            }
        }
        violations.extend(rules.into_iter().map(|rule| Violation {
            parameter: label.clone(),
            rule,
        }));
    }

    if violations.is_empty() {
        // Only a template whose every parameter is sound has a policy to cost.
        violations = crate::admission::bound_violations(&params);
    }
    if violations.is_empty() {
        Ok(Compiled { params })
    } else {
        Err(Error::Template(Violations(violations)))
    }
}

/// The required/locked/default combinations.
fn default_rules(spec: &ParameterSpec, rules: &mut Vec<Rule>) {
    let has_default = spec.default.is_some();
    if spec.locked && !has_default {
        rules.push(Rule::LockedWithoutDefault);
    }
    if spec.required && has_default {
        rules.push(Rule::RequiredWithDefault);
    }
    if !spec.required && !has_default && !spec.locked {
        rules.push(Rule::NoDefaultOrRequired);
    }
}

/// Builds the value rules, pushing a rule for every field that does not fit the type.
/// `None` when the rules could not be built.
fn kind(spec: &ParameterSpec, rules: &mut Vec<Rule>) -> Option<Kind> {
    let before = rules.len();
    let element = if spec.type_ == ParameterType::List {
        if spec.max_items.is_none() {
            rules.push(Rule::FieldRequired("maxItems"));
        }
        match spec.items {
            None => {
                rules.push(Rule::FieldRequired("items"));
                None
            }
            Some(ParameterType::List | ParameterType::Bool) => {
                rules.push(Rule::InvalidItems);
                None
            }
            Some(t) => Some(t),
        }
    } else {
        if spec.items.is_some() {
            rules.push(Rule::FieldNotAllowed("items"));
        }
        if spec.max_items.is_some() {
            rules.push(Rule::FieldNotAllowed("maxItems"));
        }
        Some(spec.type_)
    };
    let element = element.and_then(|t| element_kind(spec, t, rules));
    if rules.len() != before {
        return None;
    }
    let element = element?;
    if spec.type_ == ParameterType::List {
        Some(Kind::List {
            max_items: usize::try_from(spec.max_items?).ok()?,
            items: Box::new(element),
        })
    } else {
        Some(element)
    }
}

/// The rules for a scalar of type `t`, checking the type-specific fields fit it.
fn element_kind(spec: &ParameterSpec, t: ParameterType, rules: &mut Vec<Rule>) -> Option<Kind> {
    let before = rules.len();
    let is = |want| t == want;

    if !is(ParameterType::String) {
        if spec.pattern.is_some() {
            rules.push(Rule::FieldNotAllowed("pattern"));
        }
        if spec.max_length.is_some() {
            rules.push(Rule::FieldNotAllowed("maxLength"));
        }
    }
    if !is(ParameterType::Int) {
        if spec.minimum.is_some() {
            rules.push(Rule::FieldNotAllowed("minimum"));
        }
        if spec.maximum.is_some() {
            rules.push(Rule::FieldNotAllowed("maximum"));
        }
    }
    if !is(ParameterType::Enum) && !spec.values.is_empty() {
        rules.push(Rule::FieldNotAllowed("values"));
    }

    let kind = match t {
        ParameterType::Bool => Some(Kind::Bool),
        ParameterType::Int => {
            if let (Some(min), Some(max)) = (spec.minimum, spec.maximum)
                && min > max
            {
                rules.push(Rule::MinimumAboveMaximum);
            }
            Some(Kind::Int {
                min: spec.minimum,
                max: spec.maximum,
            })
        }
        ParameterType::Enum => {
            if spec.values.is_empty() {
                rules.push(Rule::FieldRequired("values"));
            }
            if spec
                .values
                .iter()
                .any(|v| v.is_empty() || v.chars().any(forbidden_char))
            {
                rules.push(Rule::InvalidEnumValue);
            }
            let unique: BTreeSet<&str> = spec.values.iter().map(String::as_str).collect();
            if unique.len() != spec.values.len() {
                rules.push(Rule::DuplicateEnumValue);
            }
            Some(Kind::Enum(spec.values.clone()))
        }
        ParameterType::String => {
            let max_len = if let Some(max) = spec.max_length {
                usize::try_from(max).ok()
            } else {
                rules.push(Rule::FieldRequired("maxLength"));
                None
            };
            let pattern = match spec.pattern.as_deref().map(compile_pattern) {
                None => None,
                Some(Ok(re)) => Some(re),
                Some(Err(rule)) => {
                    rules.push(rule);
                    None
                }
            };
            max_len.map(|max_len| Kind::String { max_len, pattern })
        }
        ParameterType::List => None,
    };
    if rules.len() == before { kind } else { None }
}

/// Compiles a template's pattern, anchored to the whole value as `^(?:pattern)$`.
///
/// The bare pattern is compiled first: a pattern that compiles on its own has balanced
/// groups, so wrapping it cannot be escaped (`a)|(b` would otherwise become an
/// unanchored alternation).
pub(crate) fn compile_pattern(pattern: &str) -> Result<Regex, Rule> {
    if pattern.len() > MAX_PATTERN_LEN || pattern.chars().any(forbidden_char) {
        return Err(Rule::InvalidPattern);
    }
    if !portable(pattern) {
        return Err(Rule::PatternNotPortable);
    }
    let build = |p: &str| {
        RegexBuilder::new(p)
            .size_limit(PATTERN_SIZE_LIMIT)
            .dfa_size_limit(PATTERN_SIZE_LIMIT)
            .build()
            .map_err(|e| match e {
                regex::Error::CompiledTooBig(_) => Rule::PatternTooComplex,
                _ => Rule::InvalidPattern,
            })
    };
    build(pattern)?;
    build(&anchored(pattern))
}

/// The pattern anchored to the whole value.
pub(crate) fn anchored(pattern: &str) -> String {
    format!("^(?:{pattern})$")
}

/// Refuses syntax that means different things to Rust's `regex` (Unicode-aware `\d`,
/// `\w`, `\s`, `\b`) and Go's RE2 (ASCII-only), and the `x` flag (Rust only).
/// Conservative: an `(?x` inside a character class is refused too.
fn portable(pattern: &str) -> bool {
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next()
                    && matches!(next, 'd' | 'D' | 'w' | 'W' | 's' | 'S' | 'b' | 'B')
                {
                    return false;
                }
            }
            '(' if chars.peek() == Some(&'?') => {
                chars.next();
                while let Some(&f) = chars.peek() {
                    if f == 'x' {
                        return false;
                    }
                    if f.is_ascii_alphabetic() || f == '-' {
                        chars.next();
                    } else {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn string(name: &str) -> ParameterSpec {
        ParameterSpec {
            name: name.into(),
            type_: ParameterType::String,
            max_length: Some(16),
            default: Some(json!("x")),
            ..ParameterSpec::default()
        }
    }

    fn rules(params: &[ParameterSpec]) -> Vec<(String, Rule)> {
        match compile(params) {
            Ok(_) => Vec::new(),
            Err(e) => e
                .violations()
                .iter()
                .map(|v| (v.parameter.clone(), v.rule.clone()))
                .collect(),
        }
    }

    fn one(p: ParameterSpec) -> Vec<Rule> {
        rules(&[p]).into_iter().map(|(_, r)| r).collect()
    }

    #[test]
    fn a_well_formed_list_passes() {
        let params = [
            string("name"),
            ParameterSpec {
                name: "enabled".into(),
                type_: ParameterType::Bool,
                default: Some(json!(true)),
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
                values: vec!["a".into(), "b".into()],
                default: Some(json!("a")),
                locked: true,
                ..ParameterSpec::default()
            },
            ParameterSpec {
                name: "ports".into(),
                type_: ParameterType::List,
                items: Some(ParameterType::Int),
                max_items: Some(4),
                minimum: Some(1),
                maximum: Some(65535),
                default: Some(json!([10800])),
                ..ParameterSpec::default()
            },
        ];
        assert_eq!(rules(&params), Vec::new());
        assert!(check_template_ok(&[]));
    }

    fn check_template_ok(p: &[ParameterSpec]) -> bool {
        crate::check_template(p).is_ok()
    }

    #[test]
    fn names_are_checked_and_invalid_ones_not_echoed() {
        let r = rules(&[string("Bad-Name\n"), string("ok"), string("ok")]);
        assert_eq!(
            r,
            vec![
                ("parameters[0]".into(), Rule::InvalidName),
                ("ok".into(), Rule::DuplicateName),
            ]
        );
    }

    #[test]
    fn fields_must_fit_the_type() {
        let p = ParameterSpec {
            name: "n".into(),
            type_: ParameterType::Int,
            pattern: Some("a".into()),
            max_length: Some(1),
            values: vec!["a".into()],
            items: Some(ParameterType::Int),
            max_items: Some(1),
            default: Some(json!(1)),
            ..ParameterSpec::default()
        };
        assert_eq!(
            one(p),
            vec![
                Rule::FieldNotAllowed("items"),
                Rule::FieldNotAllowed("maxItems"),
                Rule::FieldNotAllowed("pattern"),
                Rule::FieldNotAllowed("maxLength"),
                Rule::FieldNotAllowed("values"),
            ]
        );
        let p = ParameterSpec {
            name: "s".into(),
            type_: ParameterType::String,
            minimum: Some(1),
            maximum: Some(2),
            default: Some(json!("")),
            ..ParameterSpec::default()
        };
        assert_eq!(
            one(p),
            vec![
                Rule::FieldNotAllowed("minimum"),
                Rule::FieldNotAllowed("maximum"),
                Rule::FieldRequired("maxLength"),
            ]
        );
    }

    #[test]
    fn list_needs_items_and_max_items_and_no_nesting() {
        let base = ParameterSpec {
            name: "l".into(),
            type_: ParameterType::List,
            default: Some(json!([])),
            ..ParameterSpec::default()
        };
        assert_eq!(
            one(base.clone()),
            vec![
                Rule::FieldRequired("maxItems"),
                Rule::FieldRequired("items")
            ]
        );
        for bad in [ParameterType::List, ParameterType::Bool] {
            let p = ParameterSpec {
                items: Some(bad),
                max_items: Some(2),
                ..base.clone()
            };
            assert_eq!(one(p), vec![Rule::InvalidItems]);
        }
        let p = ParameterSpec {
            items: Some(ParameterType::String),
            max_items: Some(2),
            ..base.clone()
        };
        assert_eq!(one(p), vec![Rule::FieldRequired("maxLength")]);
        let p = ParameterSpec {
            items: Some(ParameterType::Enum),
            max_items: Some(2),
            values: vec!["a".into()],
            ..base
        };
        assert_eq!(one(p), Vec::new());
    }

    #[test]
    fn bounds_and_enum_values() {
        let p = ParameterSpec {
            name: "n".into(),
            type_: ParameterType::Int,
            minimum: Some(5),
            maximum: Some(4),
            required: true,
            ..ParameterSpec::default()
        };
        assert_eq!(one(p), vec![Rule::MinimumAboveMaximum]);
        let e = |values: &[&str]| ParameterSpec {
            name: "e".into(),
            type_: ParameterType::Enum,
            values: values.iter().map(|s| (*s).to_owned()).collect(),
            required: true,
            ..ParameterSpec::default()
        };
        assert_eq!(one(e(&[])), vec![Rule::FieldRequired("values")]);
        assert_eq!(one(e(&["a", "a"])), vec![Rule::DuplicateEnumValue]);
        assert_eq!(one(e(&[""])), vec![Rule::InvalidEnumValue]);
        assert_eq!(one(e(&["a\nb"])), vec![Rule::InvalidEnumValue]);
    }

    #[test]
    fn default_required_locked_combinations() {
        let p = |required, locked, default: Option<serde_json::Value>| ParameterSpec {
            required,
            locked,
            default,
            ..string("s")
        };
        assert_eq!(one(p(false, false, None)), vec![Rule::NoDefaultOrRequired]);
        assert_eq!(
            one(p(true, false, Some(json!("a")))),
            vec![Rule::RequiredWithDefault]
        );
        assert_eq!(one(p(false, true, None)), vec![Rule::LockedWithoutDefault]);
        assert_eq!(one(p(true, true, None)), vec![Rule::LockedWithoutDefault]);
        assert_eq!(one(p(false, true, Some(json!("a")))), Vec::new());
        assert_eq!(one(p(true, false, None)), Vec::new());
    }

    #[test]
    fn defaults_pass_their_own_rules() {
        let p = ParameterSpec {
            pattern: Some("[a-z]+".into()),
            default: Some(json!("ABC")),
            ..string("s")
        };
        assert_eq!(
            one(p),
            vec![Rule::InvalidDefault(Box::new(Rule::PatternMismatch))]
        );
        let p = ParameterSpec {
            default: Some(json!(1)),
            ..string("s")
        };
        assert_eq!(
            one(p),
            vec![Rule::InvalidDefault(Box::new(Rule::WrongType("a string")))]
        );
    }

    #[test]
    fn patterns_compile_anchored_and_bounded() {
        let re = compile_pattern("a|ab").unwrap();
        assert!(re.is_match("ab"));
        assert!(!re.is_match("abc"));
        assert!(!re.is_match("xa"));
        // A pattern that would escape the wrapping does not compile on its own.
        assert_eq!(compile_pattern("a)|(b").unwrap_err(), Rule::InvalidPattern);
        assert_eq!(compile_pattern("(").unwrap_err(), Rule::InvalidPattern);
        assert_eq!(compile_pattern("a\\").unwrap_err(), Rule::InvalidPattern);
        assert_eq!(
            compile_pattern(&"a".repeat(MAX_PATTERN_LEN + 1)).unwrap_err(),
            Rule::InvalidPattern
        );
        assert_eq!(compile_pattern("a\nb").unwrap_err(), Rule::InvalidPattern);
        assert_eq!(
            compile_pattern("(?:[a-z]{1,1000}){1,1000}").unwrap_err(),
            Rule::PatternTooComplex
        );
        // Multi-line flags stay inside the wrapping group.
        let re = compile_pattern("(?m)a").unwrap();
        assert!(!re.is_match("a\nb"));
    }

    #[test]
    fn non_portable_patterns_refused() {
        for p in [
            r"\d+",
            r"\w",
            r"[\s]",
            r"\bword",
            r"\D",
            "(?x)a # comment",
            "(?ix:a)",
        ] {
            assert_eq!(
                compile_pattern(p).unwrap_err(),
                Rule::PatternNotPortable,
                "{p}"
            );
        }
        for p in [
            r"\\d", r"[0-9]+", r"\pL+", r"\x{41}", "(?i)a", "(?P<x>a)", "(?<x>a)",
        ] {
            assert!(compile_pattern(p).is_ok(), "{p}");
        }
    }
}
