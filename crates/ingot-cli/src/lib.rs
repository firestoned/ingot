// Copyright (c) 2026 Erick Bourgeois, ingot
// SPDX-License-Identifier: Apache-2.0

//! The `ingot` command line, for template authors (roadmap 13, C0).
//!
//! `template lint` and `template render --dry-run` run the same checks the controller runs
//! (`ingot-schema`'s template check and validator, then `ingot-render`), against files, so
//! an author sees a refusal before a cluster does. `template publish` refuses with a
//! non-zero exit until it is built: a subcommand that printed nothing and exited zero would
//! read as "this template is fine".

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use clap::{Parser, Subcommand};
use ingot_api::{AppInstance, AppTemplate};

/// The `ingot` command line.
#[derive(Parser, Debug)]
#[command(
    name = "ingot",
    version,
    about = "Author, check and publish ingot app templates"
)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level commands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Work with an app template.
    #[command(subcommand)]
    Template(TemplateCommand),
}

/// `ingot template ...`
#[derive(Subcommand, Debug)]
pub enum TemplateCommand {
    /// Check an `AppTemplate` YAML file against the template spec.
    Lint {
        /// The `AppTemplate` YAML file.
        path: PathBuf,
    },
    /// Validate an `AppInstance`'s values against a template and print the user-data it
    /// renders, without creating anything.
    Render {
        /// The `AppTemplate` YAML file.
        path: PathBuf,
        /// An `AppInstance` YAML file whose `spec.values` to render with. Without one,
        /// every parameter takes its default.
        #[arg(long)]
        values: Option<PathBuf>,
        /// Required: rendering here never touches a cluster.
        #[arg(long, required = true)]
        dry_run: bool,
    },
    /// Publish a template as a signed OCI artifact.
    Publish {
        /// The template directory.
        path: PathBuf,
        /// The OCI reference to publish to.
        #[arg(long)]
        to: String,
    },
}

/// Runs one parsed command, writing its output to stdout.
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    run_to(cli, &mut std::io::stdout().lock())
}

/// Runs one parsed command, writing its output to `out`.
pub fn run_to(cli: &Cli, out: &mut impl Write) -> anyhow::Result<()> {
    match &cli.command {
        Command::Template(TemplateCommand::Lint { path }) => {
            let template = read_template(path)?;
            ingot_schema::check_template(&template.spec.parameters)
                .with_context(|| format!("{}: the template is invalid", path.display()))?;
            writeln!(
                out,
                "{}: {} {} ok",
                path.display(),
                template.metadata.name.as_deref().unwrap_or_default(),
                template.spec.version
            )?;
            Ok(())
        }
        Command::Template(TemplateCommand::Render { path, values, .. }) => {
            let template = read_template(path)?;
            ingot_schema::check_template(&template.spec.parameters)
                .with_context(|| format!("{}: the template is invalid", path.display()))?;
            let instance = values.as_deref().map(read_instance).transpose()?;
            let (namespace, name, given) = match &instance {
                Some(i) => {
                    if i.spec.template_ref.version != template.spec.version {
                        bail!(
                            "the AppInstance pins template version {}, the template is {}",
                            i.spec.template_ref.version,
                            template.spec.version
                        );
                    }
                    (
                        i.metadata
                            .namespace
                            .clone()
                            .unwrap_or_else(|| "default".into()),
                        i.metadata.name.clone().unwrap_or_else(|| "dry-run".into()),
                        i.spec.values.clone(),
                    )
                }
                None => ("default".into(), "dry-run".into(), BTreeMap::new()),
            };
            let validated = ingot_schema::validate(&template.spec.parameters, &given)
                .context("the values are invalid")?;
            let ctx = ingot_render::RenderContext {
                namespace,
                hostname: name.clone(),
                name,
            };
            let rendered = ingot_render::render(&template.spec, &validated, &ctx)
                .context("the template does not render")?;
            out.write_all(rendered.user_data.as_bytes())?;
            Ok(())
        }
        Command::Template(TemplateCommand::Publish { .. }) => {
            bail!("template publishing is not implemented yet (roadmap 13)")
        }
    }
}

/// Reads an `AppTemplate` from a YAML file, refusing any other kind.
fn read_template(path: &Path) -> anyhow::Result<AppTemplate> {
    read_kind(path, "AppTemplate")
}

/// Reads an `AppInstance` from a YAML file, refusing any other kind.
fn read_instance(path: &Path) -> anyhow::Result<AppInstance> {
    read_kind(path, "AppInstance")
}

/// Reads one `ingot.io/v1alpha1` object of `kind` from a YAML file. The derived types do
/// not keep `apiVersion` and `kind`, so they are checked on the parsed document first.
fn read_kind<T: serde::de::DeserializeOwned>(path: &Path, kind: &str) -> anyhow::Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let doc: serde_json::Value =
        serde_saphyr::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    if doc["apiVersion"] != "ingot.io/v1alpha1" || doc["kind"] != kind {
        bail!("{}: not an ingot.io/v1alpha1 {kind}", path.display());
    }
    serde_json::from_value(doc).with_context(|| format!("parsing {} as an {kind}", path.display()))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// The example template (also what the kind tier applies).
    fn example() -> PathBuf {
        root().join("examples/apache-ignite/apptemplate.yaml")
    }

    /// Its example instance.
    fn example_values() -> PathBuf {
        root().join("examples/apache-ignite/appinstance.yaml")
    }

    /// An instance of the example template with a value out of bounds.
    fn invalid_values() -> PathBuf {
        root().join("dev/examples/appinstance-invalid-values.yaml")
    }

    fn file(text: &str) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().expect("temp file");
        f.write_all(text.as_bytes()).expect("written");
        f
    }

    fn run_args(args: &[&str]) -> (anyhow::Result<()>, String) {
        let cli = Cli::try_parse_from(args).expect("parses");
        let mut out = Vec::new();
        let result = run_to(&cli, &mut out);
        (result, String::from_utf8(out).expect("utf-8"))
    }

    fn path_str(p: &Path) -> &str {
        p.to_str().expect("utf-8 path")
    }

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn render_without_dry_run_is_refused() {
        assert!(Cli::try_parse_from(["ingot", "template", "render", "t"]).is_err());
    }

    #[test]
    fn publish_is_not_built_and_fails() {
        let (result, _) = run_args(&[
            "ingot",
            "template",
            "publish",
            "t",
            "--to",
            "registry.internal:5000/t:1",
        ]);
        assert!(result.is_err());
    }

    #[test]
    fn lint_agrees_with_the_template_check() {
        let t: AppTemplate = read_template(&example()).expect("the example parses");
        let (result, out) = run_args(&["ingot", "template", "lint", path_str(&example())]);
        assert_eq!(
            result.is_ok(),
            ingot_schema::check_template(&t.spec.parameters).is_ok(),
            "{result:?}"
        );
        if result.is_ok() {
            assert!(out.contains("apache-ignite 2.17.0-1 ok"), "{out}");
        }
    }

    #[test]
    fn lint_refuses_a_missing_file_malformed_yaml_and_another_kind() {
        let (result, _) = run_args(&["ingot", "template", "lint", "/nonexistent/template.yaml"]);
        assert!(result.unwrap_err().to_string().contains("reading"));

        let bad = file("spec: [unclosed\n");
        let (result, _) = run_args(&["ingot", "template", "lint", path_str(bad.path())]);
        assert!(result.unwrap_err().to_string().contains("parsing"));

        let other = file("apiVersion: v1\nkind: ConfigMap\nmetadata: { name: x }\n");
        let (result, _) = run_args(&["ingot", "template", "lint", path_str(other.path())]);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("not an ingot.io/v1alpha1 AppTemplate")
        );
    }

    #[test]
    fn lint_refuses_a_parameter_with_neither_default_nor_required() {
        let original = std::fs::read_to_string(example()).unwrap();
        // heapMiB's default, the parameter not being required.
        let text = original.replacen("      default: 1024\n", "", 1);
        assert_ne!(text, original, "the example still sets heapMiB's default");
        let t = file(&text);
        let (result, _) = run_args(&["ingot", "template", "lint", path_str(t.path())]);
        assert!(result.is_err());
    }

    #[test]
    fn render_refuses_an_instance_of_another_version() {
        let text = std::fs::read_to_string(example_values())
            .unwrap()
            .replace("version: 2.17.0-1", "version: 9.9.9");
        let i = file(&text);
        let (result, out) = run_args(&[
            "ingot",
            "template",
            "render",
            path_str(&example()),
            "--values",
            path_str(i.path()),
            "--dry-run",
        ]);
        assert!(result.is_err());
        assert_eq!(out, "", "nothing printed on a refusal");
    }

    #[test]
    fn render_refuses_values_out_of_bounds_and_prints_nothing() {
        let instance = invalid_values();
        let (result, out) = run_args(&[
            "ingot",
            "template",
            "render",
            path_str(&example()),
            "--values",
            path_str(&instance),
            "--dry-run",
        ]);
        assert!(result.is_err());
        assert_eq!(out, "");
    }

    #[test]
    fn render_prints_exactly_what_the_renderer_renders() {
        let instance_path = example_values();
        let (result, out) = run_args(&[
            "ingot",
            "template",
            "render",
            path_str(&example()),
            "--values",
            path_str(&instance_path),
            "--dry-run",
        ]);
        let t: AppTemplate = read_template(&example()).unwrap();
        let i: AppInstance = read_instance(&instance_path).unwrap();
        let expected = ingot_schema::check_template(&t.spec.parameters)
            .ok()
            .and_then(|()| ingot_schema::validate(&t.spec.parameters, &i.spec.values).ok())
            .and_then(|v| {
                ingot_render::render(
                    &t.spec,
                    &v,
                    &ingot_render::RenderContext {
                        namespace: "default".into(),
                        name: "orders-cache".into(),
                        hostname: "orders-cache".into(),
                    },
                )
                .ok()
            });
        if let Some(r) = expected {
            result.expect("renders");
            assert_eq!(out, r.user_data);
        } else {
            assert!(result.is_err(), "the CLI fails where the pure crates do");
            assert_eq!(out, "");
        }
    }
}
