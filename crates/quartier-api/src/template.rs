// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! `AppTemplate`: a vetted application, written and versioned by the platform team.
//!
//! A template is trusted code (ADR-0003): it declares the parameters a customer may set
//! (the only customer input that exists) and the workload it renders. The workload kind
//! is a closed set implemented in `quartier-render`; a template cannot carry cloud-config,
//! scripts or a string template.

use kube::CustomResource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::any_value;

/// The specification of one version of a vetted application.
#[derive(CustomResource, Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[kube(
    group = "quartier.io",
    version = "v1alpha1",
    kind = "AppTemplate",
    plural = "apptemplates",
    shortname = "atpl",
    derive = "PartialEq",
    printcolumn = r#"{"name":"Version","type":"string","jsonPath":".spec.version"}"#,
    printcolumn = r#"{"name":"Workload","type":"string","jsonPath":".spec.workload.kind"}"#,
    printcolumn = r#"{"name":"State","type":"string","jsonPath":".spec.stateClass"}"#
)]
#[serde(rename_all = "camelCase")]
pub struct AppTemplateSpec {
    /// The template's semantic version. An instance pins the version it was validated
    /// against; an upgrade is a replacement (ADR-0005).
    pub version: String,
    /// A one-line, human-readable description for catalogues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The SPDX license expression of the application the template installs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Where the application's state lives, which decides how a rebuild treats it.
    pub state_class: StateClass,
    /// The parameters a customer may set on an `AppInstance`. Nothing else is accepted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterSpec>,
    /// What the template runs, from the closed set of workload kinds.
    pub workload: WorkloadSpec,
    /// The VM the workload runs on: banlieue names, chosen by the platform.
    pub machine: MachineSpec,
}

/// Where an application's state lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum StateClass {
    /// No state survives a rebuild.
    Stateless,
    /// State lives on a retained data disk that outlives each VM.
    VolumeBacked,
    /// State is replicated across ordinal members that rebuild one at a time.
    Clustered,
}

/// One customer-settable parameter. Flat rather than an enum per type, so the CRD
/// schema stays structural; `quartier-schema` refuses a spec whose fields do not fit its
/// `type` (for example `pattern` on an `Int`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParameterSpec {
    /// The parameter's name, as an `AppInstance`'s `values` key: `^[a-z][a-zA-Z0-9]{0,62}$`.
    pub name: String,
    /// The value's type.
    #[serde(rename = "type")]
    pub type_: ParameterType,
    /// Human-readable help.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `Int`, and `List` of `Int`: the inclusive minimum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<i64>,
    /// `Int`, and `List` of `Int`: the inclusive maximum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<i64>,
    /// `Enum`: the allowed values, exactly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    /// `String`, and `List` of `String`: an anchored RE2 pattern the whole value matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// `String`, and `List` of `String`: the maximum length in bytes (required for strings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    /// `List`: the element type (`Int`, `String` or `Enum`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<ParameterType>,
    /// `List`: the maximum number of elements (required for lists).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u32>,
    /// The value used when the instance sets none. A parameter with neither a default
    /// nor `required: true` is refused when the template is checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "any_value")]
    pub default: Option<serde_json::Value>,
    /// The instance must set it.
    #[serde(default)]
    pub required: bool,
    /// Locked: the default is the only accepted value, visible to the customer but not
    /// theirs to change. A locked parameter needs a default.
    #[serde(default)]
    pub locked: bool,
}

/// A parameter's type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ParameterType {
    /// `true` or `false`.
    #[default]
    Bool,
    /// A 64-bit integer within `minimum..=maximum`.
    Int,
    /// One of `values`.
    Enum,
    /// A string matching `pattern`, at most `maxLength` bytes.
    String,
    /// At most `maxItems` elements of type `items`.
    List,
}

/// What a template runs. The kind selects a builder in `quartier-render`; the remaining
/// fields are the platform's pins for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkloadSpec {
    /// The workload kind.
    pub kind: WorkloadKind,
    /// Downloads the workload needs, each pinned by digest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<ArtifactSpec>,
    /// Distribution packages installed at first boot. An interim until per-template
    /// images exist (roadmap 08, B2); platform-chosen, never customer-settable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
}

/// The closed set of workload kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum WorkloadKind {
    /// Apache Ignite 2.x, one server node (roadmap 15, C2).
    Ignite,
}

/// A download, pinned by digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSpec {
    /// A name the workload builder refers to, for example `distribution`.
    pub name: String,
    /// An `https://` URL.
    pub url: String,
    /// The SHA-512 of the file, lowercase hex.
    pub sha512: String,
}

/// The banlieue shape of the VM: names the platform chose for the template.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MachineSpec {
    /// The banlieue `VMClass`.
    pub class_name: String,
    /// The banlieue `VMImage`; it must boot cloud-init.
    pub image_name: String,
}
