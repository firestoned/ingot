// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The renderer's view of an instance's values.
//!
//! [`render`](crate::render) adapts a [`Validated`] into a plain map so workload builders
//! (and their tests) work against one input shape. Accessors name the parameter and the
//! rule on refusal and never echo the value: it is customer data.

use std::collections::BTreeMap;

use quartier_schema::{Validated, Value};

use crate::Error;

/// Every parameter's value, by name.
pub(crate) type Values = BTreeMap<String, Value>;

/// Copies a validator result into the renderer's input shape.
pub(crate) fn from_validated(validated: &Validated) -> Values {
    validated
        .iter()
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .collect()
}

/// The value of `name`, or a template error when the template does not declare it.
fn get<'v>(values: &'v Values, name: &str) -> Result<&'v Value, Error> {
    values
        .get(name)
        .ok_or_else(|| Error::Template(format!("parameter {name} is not declared")))
}

/// A `String` or `Enum` parameter.
pub(crate) fn string<'v>(values: &'v Values, name: &str) -> Result<&'v str, Error> {
    match get(values, name)? {
        Value::String(s) => Ok(s),
        _ => Err(Error::Template(format!(
            "parameter {name} must be a String or Enum"
        ))),
    }
}

/// An `Int` parameter.
pub(crate) fn int(values: &Values, name: &str) -> Result<i64, Error> {
    match get(values, name)? {
        Value::Int(i) => Ok(*i),
        _ => Err(Error::Template(format!("parameter {name} must be an Int"))),
    }
}

/// A `Bool` parameter.
pub(crate) fn boolean(values: &Values, name: &str) -> Result<bool, Error> {
    match get(values, name)? {
        Value::Bool(b) => Ok(*b),
        _ => Err(Error::Template(format!("parameter {name} must be a Bool"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        BTreeMap::from([
            ("s".to_owned(), Value::String("x".to_owned())),
            ("i".to_owned(), Value::Int(3)),
            ("b".to_owned(), Value::Bool(true)),
        ])
    }

    #[test]
    fn typed_accessors_return_their_type() {
        let v = values();
        assert_eq!(string(&v, "s").unwrap(), "x");
        assert_eq!(int(&v, "i").unwrap(), 3);
        assert!(boolean(&v, "b").unwrap());
    }

    #[test]
    fn a_missing_parameter_is_a_template_error() {
        assert!(matches!(int(&values(), "nope"), Err(Error::Template(_))));
    }

    #[test]
    fn a_wrongly_typed_parameter_is_a_template_error() {
        let v = values();
        assert!(matches!(int(&v, "s"), Err(Error::Template(_))));
        assert!(matches!(string(&v, "i"), Err(Error::Template(_))));
        assert!(matches!(boolean(&v, "i"), Err(Error::Template(_))));
    }
}
