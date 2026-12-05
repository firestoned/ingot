// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! Template parameter types and the validator: half of quartier's security core.
//!
//! Every value a customer supplies on an `AppInstance` is checked here against the
//! parameters its `AppTemplate` declares, and against nothing else (ADR-0003). The same
//! checks run twice: at admission, as a CEL policy generated from the template
//! ([`admission_policy`]), and again in the controller ([`validate`]) before anything is
//! rendered.
//!
//! Pure: no I/O, no async, no unsafe.

#![forbid(unsafe_code)]

mod admission;
mod check;
mod rules;
mod values;

use std::collections::BTreeMap;
use std::fmt;

use quartier_api::ParameterSpec;

pub use admission::{
    AdmissionPolicy, MAX_EXPRESSION_COST, MAX_POLICY_COST, MAX_POLICY_TEXT,
    POLICY_DIGEST_ANNOTATION, PolicyCost, admission_policy, policy_cost, policy_name,
    template_name_ok,
};
pub use rules::{Rule, Violation};

/// A value that passed validation, in the parameter's own type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// A `Bool` parameter.
    Bool(bool),
    /// An `Int` parameter.
    Int(i64),
    /// A `String` or `Enum` parameter.
    String(String),
    /// A `List` parameter.
    List(Vec<Value>),
}

impl Value {
    /// The boolean, if this is a `Bool`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The integer, if this is an `Int`.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// The string, if this is a `String` or an `Enum`.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// The elements, if this is a `List`.
    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }
}

/// Every declared parameter with its validated value (the instance's, or the default).
/// Only [`validate`] builds one, so holding a `Validated` is proof the check ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validated {
    values: BTreeMap<String, Value>,
}

impl Validated {
    /// The value of parameter `name`, if the template declares it.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// The value of `Bool` parameter `name`.
    pub fn get_bool(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(Value::as_bool)
    }

    /// The value of `Int` parameter `name`.
    pub fn get_int(&self, name: &str) -> Option<i64> {
        self.get(name).and_then(Value::as_int)
    }

    /// The value of `String` or `Enum` parameter `name`.
    pub fn get_str(&self, name: &str) -> Option<&str> {
        self.get(name).and_then(Value::as_str)
    }

    /// The elements of `List` parameter `name`.
    pub fn get_list(&self, name: &str) -> Option<&[Value]> {
        self.get(name).and_then(Value::as_list)
    }

    /// Every value, by parameter name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v))
    }
}

/// A list of violations, displayed `; `-separated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violations(pub Vec<Violation>);

impl fmt::Display for Violations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, v) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            write!(f, "{v}")?;
        }
        Ok(())
    }
}

/// Why a template or a value was refused. Messages name the parameter and the rule,
/// never echo the refused value back (it is customer data and may be hostile).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The capability is not built yet. Fail closed: nothing validates by default.
    #[error("parameter validation is not implemented yet (roadmap 01)")]
    NotImplemented,
    /// The template's parameter list is not self-consistent; every problem found.
    #[error("template parameters refused: {0}")]
    Template(Violations),
    /// An instance's values broke the template's rules; every problem found.
    #[error("values refused: {0}")]
    Values(Violations),
    /// The template name cannot name a Kubernetes admission policy.
    #[error("template name is not a DNS subdomain of at most {max} characters")]
    TemplateName {
        /// The longest name accepted.
        max: usize,
    },
}

impl Error {
    /// The violations this error carries, if any.
    pub fn violations(&self) -> &[Violation] {
        match self {
            Self::Template(v) | Self::Values(v) => &v.0,
            Self::NotImplemented | Self::TemplateName { .. } => &[],
        }
    }
}

/// A template's parameter list, checked once with its patterns compiled, for validating
/// many instances against the same template.
#[derive(Debug)]
pub struct Schema {
    compiled: check::Compiled,
}

impl Schema {
    /// Checks the parameter list as [`check_template`] does and keeps the compiled rules.
    pub fn new(parameters: &[ParameterSpec]) -> Result<Self, Error> {
        check::compile(parameters).map(|compiled| Self { compiled })
    }

    /// Validates an instance's `values`, exactly as [`validate`] does.
    pub fn validate(
        &self,
        values: &BTreeMap<String, serde_json::Value>,
    ) -> Result<Validated, Error> {
        values::validate(&self.compiled, values).map(|values| Validated { values })
    }
}

/// Checks a template's parameter list is self-consistent (names, types and their
/// fields, defaults that pass their own rules, locked parameters with a default), and
/// that its admission policy fits the API server's CEL cost limits and `kubectl apply`
/// with room to spare (ADR-0013).
pub fn check_template(parameters: &[ParameterSpec]) -> Result<(), Error> {
    check::compile(parameters).map(|_| ())
}

/// Validates an instance's `values` against the template's parameters, filling every
/// omitted parameter from its default. The template is checked first; a template that
/// fails [`check_template`] validates nothing.
pub fn validate(
    parameters: &[ParameterSpec],
    values: &BTreeMap<String, serde_json::Value>,
) -> Result<Validated, Error> {
    Schema::new(parameters)?.validate(values)
}
