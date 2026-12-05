// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The rules a template or a value can break, and the shared character and name checks.

use std::fmt;

/// One broken rule, and the parameter it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// The parameter's name. When the name itself is unsafe to print (an invalid template
    /// name, or a customer's unknown key that is not a valid parameter name) this is a
    /// placeholder such as `parameters[3]` or `(unprintable key)`.
    pub parameter: String,
    /// The rule broken.
    pub rule: Rule,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "parameter {}: {}", self.parameter, self.rule)
    }
}

/// A rule a template's parameter list or an instance's value can break. No variant
/// carries the refused value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    // ----- template rules -----
    /// The name does not match `^[a-z][a-zA-Z0-9]{0,62}$`.
    InvalidName,
    /// Another parameter has the same name.
    DuplicateName,
    /// The field does not apply to this parameter's type.
    FieldNotAllowed(&'static str),
    /// The field is required for this parameter's type.
    FieldRequired(&'static str),
    /// `minimum` is greater than `maximum`.
    MinimumAboveMaximum,
    /// `values` holds an empty string or a control character.
    InvalidEnumValue,
    /// `values` holds the same string twice.
    DuplicateEnumValue,
    /// A list's `items` is `List` or `Bool`; elements are `Int`, `String` or `Enum`.
    InvalidItems,
    /// The pattern does not compile, or is longer than the limit.
    InvalidPattern,
    /// The compiled pattern exceeds the size limit.
    PatternTooComplex,
    /// The pattern uses syntax whose meaning differs between the controller's regex
    /// engine and the API server's (`\d`, `\w`, `\s`, `\b` and their negations, the `x`
    /// flag); write an explicit class such as `[0-9]` instead.
    PatternNotPortable,
    /// A locked parameter has no default.
    LockedWithoutDefault,
    /// A required parameter has a default (it could never be used).
    RequiredWithDefault,
    /// The parameter is neither required nor has a default.
    NoDefaultOrRequired,
    /// The default breaks the parameter's own rules.
    InvalidDefault(Box<Rule>),
    /// One of the admission policy's expressions for this parameter could cost the API
    /// server more than [`MAX_EXPRESSION_COST`](crate::MAX_EXPRESSION_COST) for a valid
    /// value (ADR-0013).
    ExpressionTooCostly,
    /// The whole admission policy could cost more than
    /// [`MAX_POLICY_COST`](crate::MAX_POLICY_COST) for a valid instance (ADR-0013).
    PolicyTooCostly,
    /// The admission policy's expressions and messages exceed
    /// [`MAX_POLICY_TEXT`](crate::MAX_POLICY_TEXT) bytes (ADR-0013).
    PolicyTooLarge,

    // ----- value rules -----
    /// The template declares no parameter with this name.
    UnknownParameter,
    /// The parameter is required and was not set.
    Missing,
    /// The parameter is locked; only its default is accepted.
    Locked,
    /// The JSON type does not match the parameter's type (no coercion).
    WrongType(&'static str),
    /// The integer is below `minimum`.
    BelowMinimum,
    /// The integer is above `maximum`.
    AboveMaximum,
    /// The string is longer than `maxLength` bytes.
    TooLong,
    /// The string holds a control, line-separator or bidirectional-override character.
    ControlCharacter,
    /// The string does not match the pattern.
    PatternMismatch,
    /// The string is not one of the enum's values.
    NotAllowed,
    /// The list has more than `maxItems` elements.
    TooManyItems,
    /// A list element broke a rule.
    Element {
        /// The element's index.
        index: usize,
        /// The rule it broke.
        rule: Box<Rule>,
    },
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => f.write_str("name must match ^[a-z][a-zA-Z0-9]{0,62}$"),
            Self::DuplicateName => f.write_str("declared more than once"),
            Self::FieldNotAllowed(field) => write!(f, "`{field}` does not apply to this type"),
            Self::FieldRequired(field) => write!(f, "`{field}` is required for this type"),
            Self::MinimumAboveMaximum => f.write_str("`minimum` is greater than `maximum`"),
            Self::InvalidEnumValue => {
                f.write_str("`values` holds an empty string or a control character")
            }
            Self::DuplicateEnumValue => f.write_str("`values` holds a duplicate"),
            Self::InvalidItems => f.write_str("`items` must be Int, String or Enum"),
            Self::InvalidPattern => f.write_str("`pattern` does not compile or is too long"),
            Self::PatternTooComplex => f.write_str("`pattern` exceeds the compiled size limit"),
            Self::PatternNotPortable => f.write_str(
                "`pattern` uses \\d, \\w, \\s, \\b (or negations) or the x flag; use explicit classes",
            ),
            Self::LockedWithoutDefault => f.write_str("locked but has no default"),
            Self::RequiredWithDefault => f.write_str("required and has a default"),
            Self::NoDefaultOrRequired => f.write_str("neither required nor has a default"),
            Self::InvalidDefault(rule) => write!(f, "default is invalid: {rule}"),
            Self::ExpressionTooCostly => f.write_str(
                "its admission check could exceed the API server's CEL cost limit; lower maxLength, maxItems or the pattern's length",
            ),
            Self::PolicyTooCostly => f.write_str(
                "the admission policy could exceed the API server's CEL cost budget; fewer or smaller parameters",
            ),
            Self::PolicyTooLarge => {
                f.write_str("the admission policy is too long to apply; fewer or shorter rules")
            }
            Self::UnknownParameter => f.write_str("not declared by the template"),
            Self::Missing => f.write_str("required and not set"),
            Self::Locked => f.write_str("locked; only the default is accepted"),
            Self::WrongType(expected) => write!(f, "must be {expected}"),
            Self::BelowMinimum => f.write_str("below the minimum"),
            Self::AboveMaximum => f.write_str("above the maximum"),
            Self::TooLong => f.write_str("longer than maxLength bytes"),
            Self::ControlCharacter => f.write_str(
                "holds a control, line-separator or bidirectional-override character",
            ),
            Self::PatternMismatch => f.write_str("does not match the pattern"),
            Self::NotAllowed => f.write_str("not one of the allowed values"),
            Self::TooManyItems => f.write_str("more than maxItems elements"),
            Self::Element { index, rule } => write!(f, "element {index}: {rule}"),
        }
    }
}

/// Whether `name` is a valid parameter name: `^[a-z][a-zA-Z0-9]{0,62}$`.
pub(crate) fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(u8::is_ascii_alphanumeric)
}

/// Whether `c` is refused in any string value, whatever the pattern: every C0 control
/// (NUL, tab and newline included), DEL, every C1 control, the line and paragraph
/// separators, and the bidirectional embeddings, overrides and isolates.
pub(crate) fn forbidden_char(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// The RE2 character class matching exactly the characters [`forbidden_char`] refuses,
/// for the admission policy's CEL.
pub(crate) const FORBIDDEN_CLASS: &str =
    r"[\x00-\x1f\x7f-\x9f\x{2028}\x{2029}\x{202a}-\x{202e}\x{2066}-\x{2069}]";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("a"));
        assert!(valid_name("heapSize2"));
        assert!(valid_name(&format!("a{}", "B".repeat(62))));
        assert!(!valid_name(&format!("a{}", "B".repeat(63))));
        assert!(!valid_name(""));
        assert!(!valid_name("Heap"));
        assert!(!valid_name("1a"));
        assert!(!valid_name("a-b"));
        assert!(!valid_name("a_b"));
        assert!(!valid_name("a\u{e9}"));
    }

    #[test]
    fn forbidden_chars() {
        for c in [
            '\0', '\t', '\n', '\r', '\u{1b}', '\u{7f}', '\u{85}', '\u{9f}',
        ] {
            assert!(forbidden_char(c), "{:?}", c as u32);
        }
        for c in [
            '\u{2028}', '\u{2029}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
        ] {
            assert!(forbidden_char(c), "{:?}", c as u32);
        }
        for c in [
            ' ', '~', 'a', '\u{a0}', '\u{e9}', '\u{202f}', '\u{2065}', '\u{206a}',
        ] {
            assert!(!forbidden_char(c), "{:?}", c as u32);
        }
    }

    #[test]
    fn forbidden_class_matches_forbidden_char_exactly() {
        let re = regex::Regex::new(&format!("^{FORBIDDEN_CLASS}$")).unwrap();
        for cp in 0..=0x2100_u32 {
            if let Some(c) = char::from_u32(cp) {
                assert_eq!(
                    re.is_match(c.encode_utf8(&mut [0; 4])),
                    forbidden_char(c),
                    "{cp:#x}"
                );
            }
        }
    }

    #[test]
    fn display_never_needs_the_value() {
        let v = Violation {
            parameter: "heap".into(),
            rule: Rule::Element {
                index: 2,
                rule: Box::new(Rule::TooLong),
            },
        };
        assert_eq!(
            v.to_string(),
            "parameter heap: element 2: longer than maxLength bytes"
        );
    }
}
