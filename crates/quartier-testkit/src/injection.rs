// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The injection corpus: customer-shaped values that must never reach rendered output
//! as anything but inert data.
//!
//! The regression suite every template runs on every change: each entry is fed through every string-typed slot of every
//! template, and the test asserts the parsed output carries the value only where the slot
//! puts it, byte for byte, and nowhere else. A new class of trick found anywhere is added
//! here first.

/// One corpus entry: what it tries, and the value.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// The class of trick, for test names and failure messages.
    pub class: &'static str,
    /// The hostile value.
    pub value: &'static str,
}

/// The corpus. Entries are distinct; group them by the syntax they attack.
pub const CORPUS: &[Entry] = &[
    // Shell metacharacters: a value that lands in a runcmd, a unit's ExecStart or a script.
    Entry {
        class: "shell-subst",
        value: "$(id)",
    },
    Entry {
        class: "shell-backtick",
        value: "`id`",
    },
    Entry {
        class: "shell-sep",
        value: "a; id",
    },
    Entry {
        class: "shell-and",
        value: "a && id",
    },
    Entry {
        class: "shell-pipe",
        value: "a | id",
    },
    Entry {
        class: "shell-newline",
        value: "a\nid",
    },
    Entry {
        class: "shell-glob",
        value: "/etc/*",
    },
    // YAML structure: a value that tries to close its scalar and open a key.
    Entry {
        class: "yaml-newline-key",
        value: "a\nruncmd: [id]",
    },
    Entry {
        class: "yaml-flow",
        value: "{runcmd: [id]}",
    },
    Entry {
        class: "yaml-anchor",
        value: "&a [*a, *a]",
    },
    Entry {
        class: "yaml-tag",
        value: "!!python/object/apply:os.system [id]",
    },
    Entry {
        class: "yaml-doc-marker",
        value: "---\nruncmd: [id]",
    },
    Entry {
        class: "yaml-comment",
        value: "a # comment",
    },
    Entry {
        class: "cloud-config-header",
        value: "#cloud-config\nruncmd: [id]",
    },
    Entry {
        class: "yaml-merge-key",
        value: "<<: *a",
    },
    Entry {
        class: "yaml-bool-word",
        value: "yes",
    },
    Entry {
        class: "yaml-null",
        value: "~",
    },
    Entry {
        class: "yaml-quote-break",
        value: "a' : b",
    },
    Entry {
        class: "yaml-doc-end",
        value: "...\n---\nruncmd: [id]",
    },
    // cloud-init's own processing: Jinja templating and part handlers.
    Entry {
        class: "cloud-init-jinja",
        value: "{{ ds.meta_data }}",
    },
    Entry {
        class: "cloud-init-jinja-header",
        value: "## template: jinja\n{% set x = 1 %}",
    },
    Entry {
        class: "cloud-init-include",
        value: "#include https://example.com/x",
    },
    // XML structure: a value that lands in an Ignite or other XML settings file.
    Entry {
        class: "xml-close",
        value: "</property><bean class=\"x\"/>",
    },
    Entry {
        class: "xml-entity",
        value: "<!DOCTYPE a [<!ENTITY x SYSTEM \"file:///etc/shadow\">]>&x;",
    },
    Entry {
        class: "xml-cdata",
        value: "<![CDATA[</a>]]>",
    },
    Entry {
        class: "xml-attr-quote",
        value: "\" class=\"java.lang.Runtime",
    },
    Entry {
        class: "xml-comment",
        value: "--><!--",
    },
    Entry {
        class: "xml-pi",
        value: "<?xml-stylesheet href=\"x\"?>",
    },
    Entry {
        class: "xml-char-ref",
        value: "&#10;&#x0;",
    },
    // Spring: bean property values are evaluated, escaping does not stop it.
    Entry {
        class: "spring-spel",
        value: "#{T(java.lang.Runtime).getRuntime().exec('id')}",
    },
    Entry {
        class: "spring-placeholder",
        value: "${user.home}",
    },
    // systemd unit syntax: a value that lands in a unit file.
    Entry {
        class: "unit-newline-directive",
        value: "a\nExecStartPre=/bin/id",
    },
    Entry {
        class: "unit-specifier",
        value: "%h/%u",
    },
    Entry {
        class: "unit-env-expansion",
        value: "$HOME ${PATH}",
    },
    Entry {
        class: "unit-line-continuation",
        value: "a \\",
    },
    // Paths: a value that lands in a path.
    Entry {
        class: "path-traversal",
        value: "../../etc/shadow",
    },
    Entry {
        class: "path-absolute",
        value: "/etc/sudoers.d/x",
    },
    // Encoding: values parsers disagree on.
    Entry {
        class: "nul",
        value: "a\0b",
    },
    Entry {
        class: "crlf",
        value: "a\r\nb",
    },
    Entry {
        class: "unicode-line-sep",
        value: "a\u{2028}b",
    },
    Entry {
        class: "tab",
        value: "a\tb",
    },
    Entry {
        class: "c1-next-line",
        value: "a\u{85}b",
    },
    Entry {
        class: "byte-order-mark",
        value: "\u{feff}a",
    },
    Entry {
        class: "xml-noncharacter",
        value: "a\u{fffe}b",
    },
    Entry {
        class: "long",
        value: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    },
    Entry {
        class: "bidi-override",
        value: "a\u{202e}b",
    },
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_entry_is_distinct() {
        let mut seen = HashSet::new();
        for e in CORPUS {
            assert!(
                seen.insert(e.value),
                "duplicate corpus value in class {}",
                e.class
            );
        }
    }

    #[test]
    fn every_class_is_named() {
        assert!(CORPUS.iter().all(|e| !e.class.is_empty()));
    }
}
