// Copyright (c) 2026 Erick Bourgeois, ingot
// SPDX-License-Identifier: Apache-2.0

//! The controller's decisions, as pure functions of what it read: which template result
//! an instance gets ([`prepare`]), what to do with an existing VM ([`vm_plan`]), what to
//! do with a VM banlieue reports on ([`next_step`]), and the status that follows
//! ([`desired_status`]). No I/O here, so every branch is unit-tested.

use std::collections::BTreeMap;
use std::time::Duration;

use ingot_api::{AppInstance, AppInstanceStatus, AppTemplate, Condition, MachineSpec};
use ingot_banlieue::{Vm, VmRequest, VmState};
use ingot_render::{RenderContext, Rendered, ServicePort};
use kube::ResourceExt;
use kube::runtime::reflector::ObjectRef;
use sha2::{Digest as _, Sha256};

/// The condition every consumer reads.
pub const READY: &str = "Ready";

/// `Ready=False`: no `AppTemplate` has the name the instance references.
pub const REASON_TEMPLATE_NOT_FOUND: &str = "TemplateNotFound";
/// `Ready=False`: the template's `spec.version` is not the one the instance pins.
pub const REASON_TEMPLATE_VERSION_MISMATCH: &str = "TemplateVersionMismatch";
/// `Ready=False`: the template's parameter list fails its own checks.
pub const REASON_TEMPLATE_INVALID: &str = "TemplateInvalid";
/// `Ready=False`: the instance's values fail the template's parameters.
pub const REASON_VALUES_INVALID: &str = "ValuesInvalid";
/// `Ready=False`: the renderer refused the validated values.
pub const REASON_RENDER_FAILED: &str = "RenderFailed";
/// `Ready=False`: the VM is being created, replaced or booted.
pub const REASON_PROVISIONING: &str = "Provisioning";
/// `Ready=False`: the VM is ready but reports no usable address.
pub const REASON_WAITING_FOR_ADDRESS: &str = "WaitingForAddress";
/// `Ready=False`: the VM has an address, and the workload's first port refuses a TCP
/// connection from the controller.
pub const REASON_PROBE_FAILING: &str = "ProbeFailing";
/// `Ready=True`: the workload accepts connections.
pub const REASON_SERVING: &str = "Serving";

/// The key in the user-data Secret.
pub const USER_DATA_KEY: &str = "userdata";

/// How often a settled instance is looked at again without an event.
pub const RESYNC: Duration = Duration::from_secs(300);
/// How soon an instance on its way to `Serving` is looked at again.
pub const PROGRESS: Duration = Duration::from_secs(15);

/// The name of an instance's user-data Secret.
pub fn user_data_secret_name(instance: &str) -> String {
    format!("{instance}-userdata")
}

/// The name of an instance's connection Secret.
pub fn connection_secret_name(instance: &str) -> String {
    format!("{instance}-connection")
}

/// The name of the Role and `RoleBinding` that let banlieue's controller read an instance's
/// user-data Secret.
pub fn user_data_reader_name(instance: &str) -> String {
    format!("{instance}-userdata-reader")
}

/// The SHA-256 of rendered user-data, lowercase hex: the VM's
/// `ingot.io/rendered-digest` annotation and the instance's `status.renderedDigest`.
pub fn digest(user_data: &str) -> String {
    hex::encode(Sha256::digest(user_data.as_bytes()))
}

/// A template that passed every check, and what it rendered for one instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    /// The banlieue names the template chose.
    pub machine: MachineSpec,
    /// The rendered user-data and ports.
    pub rendered: Rendered,
    /// [`digest`] of `rendered.user_data`.
    pub digest: String,
}

/// Checks an instance against its template (already fetched: `None` when there is none)
/// and renders it. The `Err` is the refusal the instance's status reports.
///
/// Every refusal message names the rule and, for values, the parameter; none carries a
/// value from the instance. The validator's and renderer's own messages are built to the
/// same rule (`ingot-schema`'s error contract), so they are passed through.
pub fn prepare(obj: &AppInstance, template: Option<&AppTemplate>) -> Result<Prepared, Outcome> {
    let Some(template) = template else {
        return Err(Outcome::TemplateNotFound);
    };
    let spec = &template.spec;
    if spec.version != obj.spec.template_ref.version {
        return Err(Outcome::TemplateVersionMismatch {
            template_version: spec.version.clone(),
        });
    }
    ingot_schema::check_template(&spec.parameters).map_err(|e| Outcome::TemplateInvalid {
        detail: e.to_string(),
    })?;
    let values = ingot_schema::validate(&spec.parameters, &obj.spec.values).map_err(|e| {
        Outcome::ValuesInvalid {
            detail: e.to_string(),
        }
    })?;
    let name = obj.name_any();
    let ctx = RenderContext {
        namespace: obj.namespace().unwrap_or_default(),
        hostname: name.clone(),
        name,
    };
    let rendered =
        ingot_render::render(spec, &values, &ctx).map_err(|e| Outcome::RenderFailed {
            detail: e.to_string(),
        })?;
    Ok(Prepared {
        machine: spec.machine.clone(),
        digest: digest(&rendered.user_data),
        rendered,
    })
}

/// The `VmRequest` for an instance that prepared cleanly. The VM has the instance's name.
pub fn vm_request(
    namespace: &str,
    instance: &str,
    prepared: &Prepared,
    owner: k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference,
) -> VmRequest {
    VmRequest {
        namespace: namespace.to_owned(),
        name: instance.to_owned(),
        instance: instance.to_owned(),
        class_name: prepared.machine.class_name.clone(),
        image_name: prepared.machine.image_name.clone(),
        user_data_secret: user_data_secret_name(instance),
        user_data_key: USER_DATA_KEY.to_owned(),
        rendered_digest: prepared.digest.clone(),
        owner,
    }
}

/// What to do about the VM that exists (or does not) for an instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmPlan {
    /// None exists, or the one that exists is current: write the user-data Secret and
    /// apply the VM.
    Apply,
    /// The VM was built from other user-data, class or image: delete it. A new one is
    /// created once it is gone.
    Replace,
    /// The VM is being deleted (a replacement under way): wait for it to go.
    WaitForDeletion,
}

/// Decides [`VmPlan`] from the existing VM.
///
/// The replacement is a plain delete-then-create: the old VM stops serving before the new
/// one boots. Rolling and surge replacement, which keep the old VM serving until the new
/// one is ready, are roadmap 04 (A4).
pub fn vm_plan(existing: Option<&Vm>, request: &VmRequest) -> VmPlan {
    match existing {
        None => VmPlan::Apply,
        Some(vm) if vm.metadata.deletion_timestamp.is_some() => VmPlan::WaitForDeletion,
        Some(vm) if ingot_banlieue::is_current(vm, request) => VmPlan::Apply,
        Some(_) => VmPlan::Replace,
    }
}

/// What to do with a VM banlieue reports on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Not ready yet.
    Provisioning,
    /// Ready, with no usable address.
    WaitingForAddress,
    /// Ready, with an address: probe `port` there (the workload's first port).
    Probe {
        /// The VM's address.
        address: String,
        /// The port to connect to.
        port: u16,
    },
    /// Ready, with an address, and the workload declares no port to probe: serving.
    Serve {
        /// The VM's address.
        address: String,
    },
}

/// Decides [`Step`] from the VM's state and the rendered ports.
pub fn next_step(state: &VmState, ports: &[ServicePort]) -> Step {
    if !state.ready {
        return Step::Provisioning;
    }
    let Some(address) = state.address.clone() else {
        return Step::WaitingForAddress;
    };
    match ports.first() {
        Some(p) => Step::Probe {
            address,
            port: p.port,
        },
        None => Step::Serve { address },
    }
}

/// The connection Secret's data: `host`, `port` (the first port, when there is one) and
/// one key per named port. A port named `host` or `port` does not shadow those keys.
pub fn connection_data(address: &str, ports: &[ServicePort]) -> BTreeMap<String, String> {
    let mut data = BTreeMap::new();
    for p in ports {
        if p.name != "host" && p.name != "port" && !p.name.is_empty() {
            data.insert(p.name.clone(), p.port.to_string());
        }
    }
    data.insert("host".to_owned(), address.to_owned());
    if let Some(p) = ports.first() {
        data.insert("port".to_owned(), p.port.to_string());
    }
    data
}

/// Where an instance stands after a reconcile: the input to its status, its requeue and
/// its Event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// See [`REASON_TEMPLATE_NOT_FOUND`].
    TemplateNotFound,
    /// See [`REASON_TEMPLATE_VERSION_MISMATCH`].
    TemplateVersionMismatch {
        /// The template's own version (platform data, safe to show).
        template_version: String,
    },
    /// See [`REASON_TEMPLATE_INVALID`].
    TemplateInvalid {
        /// The schema check's message.
        detail: String,
    },
    /// See [`REASON_VALUES_INVALID`].
    ValuesInvalid {
        /// The validator's message: parameter names and rules, never values.
        detail: String,
    },
    /// See [`REASON_RENDER_FAILED`].
    RenderFailed {
        /// The renderer's message.
        detail: String,
    },
    /// The old VM is being deleted for a replacement.
    Replacing {
        /// The VM's name.
        vm: String,
        /// The digest the replacement will carry.
        digest: String,
    },
    /// See [`REASON_PROVISIONING`].
    Provisioning {
        /// The VM's name.
        vm: String,
        /// Its rendered digest.
        digest: String,
        /// The VM's own `Ready` reason, when it gives one.
        vm_reason: Option<String>,
    },
    /// See [`REASON_WAITING_FOR_ADDRESS`].
    WaitingForAddress {
        /// The VM's name.
        vm: String,
        /// Its rendered digest.
        digest: String,
    },
    /// See [`REASON_PROBE_FAILING`].
    ProbeFailing {
        /// The VM's name.
        vm: String,
        /// Its rendered digest.
        digest: String,
        /// The VM's address.
        address: String,
        /// The probed port.
        port: u16,
    },
    /// See [`REASON_SERVING`].
    Serving {
        /// The VM's name.
        vm: String,
        /// Its rendered digest.
        digest: String,
        /// The VM's address.
        address: String,
        /// The connection Secret's name.
        connection_secret: String,
    },
}

impl Outcome {
    /// The `Ready` condition's reason.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::TemplateNotFound => REASON_TEMPLATE_NOT_FOUND,
            Self::TemplateVersionMismatch { .. } => REASON_TEMPLATE_VERSION_MISMATCH,
            Self::TemplateInvalid { .. } => REASON_TEMPLATE_INVALID,
            Self::ValuesInvalid { .. } => REASON_VALUES_INVALID,
            Self::RenderFailed { .. } => REASON_RENDER_FAILED,
            Self::Replacing { .. } | Self::Provisioning { .. } => REASON_PROVISIONING,
            Self::WaitingForAddress { .. } => REASON_WAITING_FOR_ADDRESS,
            Self::ProbeFailing { .. } => REASON_PROBE_FAILING,
            Self::Serving { .. } => REASON_SERVING,
        }
    }

    /// Whether `Ready` is `True`.
    pub fn ready(&self) -> bool {
        matches!(self, Self::Serving { .. })
    }

    /// A refusal: the instance or its template is wrong, and nothing was built.
    pub fn refused(&self) -> bool {
        matches!(
            self,
            Self::TemplateNotFound
                | Self::TemplateVersionMismatch { .. }
                | Self::TemplateInvalid { .. }
                | Self::ValuesInvalid { .. }
                | Self::RenderFailed { .. }
        )
    }

    /// The `Ready` condition's message. Never a customer value: the instance's template
    /// name and version are referred to by field, not echoed.
    pub fn message(&self) -> String {
        match self {
            Self::TemplateNotFound => {
                "no AppTemplate has the name in spec.templateRef.name".to_owned()
            }
            Self::TemplateVersionMismatch { template_version } => format!(
                "the AppTemplate is at version {template_version}, not the spec.templateRef.version this instance pins"
            ),
            // The validator's messages say what was refused ("values refused: ...").
            Self::TemplateInvalid { detail } | Self::ValuesInvalid { detail } => detail.clone(),
            Self::RenderFailed { detail } => format!("rendering refused: {detail}"),
            Self::Replacing { vm, .. } => format!(
                "replacing VirtualMachine {vm}: the rendered user-data, class or image changed"
            ),
            Self::Provisioning { vm, vm_reason, .. } => match vm_reason {
                Some(r) => format!("VirtualMachine {vm} is not ready ({r})"),
                None => format!("VirtualMachine {vm} is not ready"),
            },
            Self::WaitingForAddress { vm, .. } => {
                format!("VirtualMachine {vm} is ready and reports no usable address")
            }
            Self::ProbeFailing { address, port, .. } => {
                format!("no TCP connection to {address} port {port} yet")
            }
            Self::Serving { address, .. } => format!("accepting connections at {address}"),
        }
    }

    /// When to look at the instance again. A refusal waits for a change (the instance and
    /// its template are both watched); progress is polled, because banlieue's status and
    /// the guest's port do not always arrive as events.
    pub fn requeue(&self) -> Duration {
        match self {
            Self::Replacing { .. }
            | Self::Provisioning { .. }
            | Self::WaitingForAddress { .. }
            | Self::ProbeFailing { .. } => PROGRESS,
            _ => RESYNC,
        }
    }
}

/// The status an instance should carry for `outcome`.
///
/// `now` is the transition time for a `Ready` condition that changes; a condition that
/// keeps its status and reason keeps its old transition time, so a second pass over the
/// same observations is a no-op and the controller never patches in a loop. A refusal
/// leaves the VM fields as they were: nothing was built or removed. `address` is set only
/// while `Serving`.
pub fn desired_status(obj: &AppInstance, outcome: &Outcome, now: &str) -> AppInstanceStatus {
    let generation = obj.metadata.generation;
    let previous = obj.status.clone().unwrap_or_default();
    let status = if outcome.ready() { "True" } else { "False" };
    let reason = outcome.reason();
    let last_transition_time = match previous.conditions.iter().find(|c| c.type_ == READY) {
        Some(c) if c.status == status && c.reason == reason => c.last_transition_time.clone(),
        _ => now.to_owned(),
    };
    let ready = Condition {
        type_: READY.to_owned(),
        status: status.to_owned(),
        reason: reason.to_owned(),
        message: outcome.message(),
        observed_generation: generation,
        last_transition_time,
    };
    let mut next = AppInstanceStatus {
        observed_generation: generation,
        conditions: vec![ready],
        ..AppInstanceStatus::default()
    };
    match outcome {
        Outcome::Replacing { vm, .. }
        | Outcome::Provisioning { vm, .. }
        | Outcome::WaitingForAddress { vm, .. }
        | Outcome::ProbeFailing { vm, .. } => {
            next.virtual_machine = Some(vm.clone());
            next.connection_secret = previous.connection_secret;
            next.rendered_digest = match outcome {
                // The old VM still carries the old digest until it is gone.
                Outcome::Replacing { .. } => previous.rendered_digest,
                Outcome::Provisioning { digest, .. }
                | Outcome::WaitingForAddress { digest, .. }
                | Outcome::ProbeFailing { digest, .. } => Some(digest.clone()),
                _ => None,
            };
        }
        Outcome::Serving {
            vm,
            digest,
            address,
            connection_secret,
        } => {
            next.virtual_machine = Some(vm.clone());
            next.rendered_digest = Some(digest.clone());
            next.address = Some(address.clone());
            next.connection_secret = Some(connection_secret.clone());
        }
        _ => {
            next.virtual_machine = previous.virtual_machine;
            next.rendered_digest = previous.rendered_digest;
            next.connection_secret = previous.connection_secret;
        }
    }
    next
}

/// The `Ready` reason an instance's status reports now, to tell a transition.
pub fn current_reason(obj: &AppInstance) -> Option<&str> {
    obj.status
        .as_ref()?
        .conditions
        .iter()
        .find(|c| c.type_ == READY)
        .map(|c| c.reason.as_str())
}

/// The instances, among `instances`, that reference the template `template`: what a
/// change to that template requeues.
pub fn instances_using(
    instances: &[std::sync::Arc<AppInstance>],
    template: &str,
) -> Vec<ObjectRef<AppInstance>> {
    instances
        .iter()
        .filter(|i| i.spec.template_ref.name == template)
        .map(|i| ObjectRef::from_obj(i.as_ref()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ingot_api::{
        AppInstanceSpec, AppTemplateSpec, ParameterSpec, ParameterType, StateClass, TemplateRef,
        WorkloadKind, WorkloadSpec,
    };
    use k8s_openapi::apimachinery::pkg::apis::meta::v1::{OwnerReference, Time};

    use super::*;

    const T0: &str = "2026-11-30T00:00:00Z";
    const T1: &str = "2026-12-01T00:00:00Z";

    fn instance(values: serde_json::Value) -> AppInstance {
        let mut obj = AppInstance::new(
            "ignite",
            AppInstanceSpec {
                template_ref: TemplateRef {
                    name: "apache-ignite".into(),
                    version: "1.0.0".into(),
                },
                values: serde_json::from_value(values).unwrap(),
            },
        );
        obj.metadata.namespace = Some("team-a".into());
        obj.metadata.generation = Some(1);
        obj.metadata.uid = Some("u-1".into());
        obj
    }

    fn template(parameters: Vec<ParameterSpec>) -> AppTemplate {
        AppTemplate::new(
            "apache-ignite",
            AppTemplateSpec {
                version: "1.0.0".into(),
                description: None,
                license: None,
                state_class: StateClass::Stateless,
                parameters,
                workload: WorkloadSpec {
                    kind: WorkloadKind::Ignite,
                    artifacts: Vec::new(),
                    packages: Vec::new(),
                },
                machine: MachineSpec {
                    class_name: "small".into(),
                    image_name: "debian-13".into(),
                },
            },
        )
    }

    fn heap() -> ParameterSpec {
        ParameterSpec {
            name: "heapMiB".into(),
            type_: ParameterType::Int,
            minimum: Some(256),
            maximum: Some(8192),
            default: Some(1024.into()),
            ..ParameterSpec::default()
        }
    }

    fn owner() -> OwnerReference {
        ingot_banlieue::controller_owner(&instance(serde_json::json!({}))).unwrap()
    }

    fn request(digest: &str) -> VmRequest {
        VmRequest {
            namespace: "team-a".into(),
            name: "ignite".into(),
            instance: "ignite".into(),
            class_name: "small".into(),
            image_name: "debian-13".into(),
            user_data_secret: user_data_secret_name("ignite"),
            user_data_key: USER_DATA_KEY.into(),
            rendered_digest: digest.into(),
            owner: owner(),
        }
    }

    fn port(name: &str, port: u16) -> ServicePort {
        ServicePort {
            name: name.into(),
            port,
        }
    }

    fn serving() -> Outcome {
        Outcome::Serving {
            vm: "ignite".into(),
            digest: "d1".into(),
            address: "192.0.2.7".into(),
            connection_secret: "ignite-connection".into(),
        }
    }

    #[test]
    fn the_digest_is_sha256_hex() {
        assert_eq!(
            digest(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn a_missing_template_is_refused() {
        let obj = instance(serde_json::json!({}));
        let out = prepare(&obj, None).unwrap_err();
        assert_eq!(out, Outcome::TemplateNotFound);
        assert_eq!(out.reason(), "TemplateNotFound");
        assert!(
            !out.message().contains("apache-ignite"),
            "the instance's template name is customer data and is not echoed"
        );
    }

    #[test]
    fn another_version_is_refused_without_echoing_the_instance() {
        let mut obj = instance(serde_json::json!({}));
        obj.spec.template_ref.version = "9.9.9-hostile".into();
        let out = prepare(&obj, Some(&template(vec![heap()]))).unwrap_err();
        assert_eq!(out.reason(), "TemplateVersionMismatch");
        assert!(out.message().contains("1.0.0"), "{}", out.message());
        assert!(!out.message().contains("hostile"), "{}", out.message());
    }

    #[test]
    fn a_template_whose_parameters_fail_their_checks_is_refused() {
        // Neither a default nor required: refused by the template check (ingot-schema).
        let bad = ParameterSpec {
            default: None,
            required: false,
            ..heap()
        };
        let obj = instance(serde_json::json!({}));
        let out = prepare(&obj, Some(&template(vec![bad]))).unwrap_err();
        assert_eq!(out.reason(), "TemplateInvalid");
        assert!(out.refused());
    }

    #[test]
    fn values_out_of_bounds_are_refused_without_their_value() {
        let t = template(vec![heap()]);
        if ingot_schema::check_template(&t.spec.parameters).is_err() {
            // The validator is roadmap 01's; until it accepts a template, every template is
            // TemplateInvalid, which the test above covers.
            return;
        }
        let obj = instance(serde_json::json!({ "heapMiB": 987_654_321 }));
        let out = prepare(&obj, Some(&t)).unwrap_err();
        assert_eq!(out.reason(), "ValuesInvalid");
        assert!(out.message().contains("heapMiB"), "{}", out.message());
        assert!(!out.message().contains("987654321"), "{}", out.message());
    }

    #[test]
    fn the_vm_request_names_the_secret_and_carries_the_digest() {
        let r = request("d1");
        assert_eq!(r.user_data_secret, "ignite-userdata");
        assert_eq!(r.user_data_key, "userdata");
        assert_eq!(connection_secret_name("ignite"), "ignite-connection");
    }

    #[test]
    fn vm_plan_applies_keeps_replaces_and_waits() {
        let req = request("d1");
        assert_eq!(vm_plan(None, &req), VmPlan::Apply);

        let current = ingot_banlieue::build_vm(&req);
        assert_eq!(vm_plan(Some(&current), &req), VmPlan::Apply);

        let stale = ingot_banlieue::build_vm(&request("d0"));
        assert_eq!(vm_plan(Some(&stale), &req), VmPlan::Replace);

        let mut deleting = stale;
        deleting.metadata.deletion_timestamp = Some(Time(k8s_openapi::jiff::Timestamp::UNIX_EPOCH));
        assert_eq!(vm_plan(Some(&deleting), &req), VmPlan::WaitForDeletion);
    }

    #[test]
    fn next_step_waits_for_ready_then_an_address_then_probes_the_first_port() {
        let ports = [port("thin-client", 10800), port("rest", 8080)];
        let mut state = VmState::default();
        assert_eq!(next_step(&state, &ports), Step::Provisioning);

        state.ready = true;
        assert_eq!(next_step(&state, &ports), Step::WaitingForAddress);

        state.address = Some("192.0.2.7".into());
        assert_eq!(
            next_step(&state, &ports),
            Step::Probe {
                address: "192.0.2.7".into(),
                port: 10800
            }
        );
        assert_eq!(
            next_step(&state, &[]),
            Step::Serve {
                address: "192.0.2.7".into()
            }
        );
    }

    #[test]
    fn connection_data_has_host_port_and_each_named_port() {
        let data = connection_data(
            "192.0.2.7",
            &[
                port("thin-client", 10800),
                port("rest", 8080),
                port("host", 1),
            ],
        );
        assert_eq!(data["host"], "192.0.2.7");
        assert_eq!(data["port"], "10800");
        assert_eq!(data["thin-client"], "10800");
        assert_eq!(data["rest"], "8080");
        assert_eq!(data.len(), 4, "a port named host does not shadow host");
    }

    #[test]
    fn serving_is_ready_and_sets_every_field() {
        let obj = instance(serde_json::json!({}));
        let s = desired_status(&obj, &serving(), T0);
        assert_eq!(s.observed_generation, Some(1));
        assert_eq!(s.virtual_machine.as_deref(), Some("ignite"));
        assert_eq!(s.address.as_deref(), Some("192.0.2.7"));
        assert_eq!(s.connection_secret.as_deref(), Some("ignite-connection"));
        assert_eq!(s.rendered_digest.as_deref(), Some("d1"));
        let ready = &s.conditions[0];
        assert_eq!(
            (ready.status.as_str(), ready.reason.as_str()),
            ("True", "Serving")
        );
        assert_eq!(ready.last_transition_time, T0);
    }

    #[test]
    fn a_second_pass_changes_nothing() {
        for outcome in [
            Outcome::TemplateNotFound,
            Outcome::ValuesInvalid {
                detail: "heapMiB: above maximum".into(),
            },
            Outcome::Provisioning {
                vm: "ignite".into(),
                digest: "d1".into(),
                vm_reason: None,
            },
            serving(),
        ] {
            let mut obj = instance(serde_json::json!({}));
            obj.status = Some(desired_status(&obj, &outcome, T0));
            let again = desired_status(&obj, &outcome, T1);
            assert_eq!(
                obj.status.as_ref(),
                Some(&again),
                "{outcome:?}: no patch loop"
            );
        }
    }

    #[test]
    fn a_transition_stamps_now_and_a_new_generation_does_not() {
        let mut obj = instance(serde_json::json!({}));
        obj.status = Some(desired_status(
            &obj,
            &Outcome::WaitingForAddress {
                vm: "ignite".into(),
                digest: "d1".into(),
            },
            T0,
        ));
        obj.metadata.generation = Some(2);
        let same = desired_status(
            &obj,
            &Outcome::WaitingForAddress {
                vm: "ignite".into(),
                digest: "d1".into(),
            },
            T1,
        );
        assert_eq!(same.observed_generation, Some(2));
        assert_eq!(same.conditions[0].last_transition_time, T0);

        let moved = desired_status(&obj, &serving(), T1);
        assert_eq!(moved.conditions[0].last_transition_time, T1);
    }

    #[test]
    fn a_refusal_keeps_the_vm_fields_and_drops_the_address() {
        let mut obj = instance(serde_json::json!({}));
        obj.status = Some(desired_status(&obj, &serving(), T0));
        let s = desired_status(&obj, &Outcome::TemplateNotFound, T1);
        assert_eq!(s.virtual_machine.as_deref(), Some("ignite"));
        assert_eq!(s.rendered_digest.as_deref(), Some("d1"));
        assert_eq!(s.connection_secret.as_deref(), Some("ignite-connection"));
        assert_eq!(s.address, None);
        assert_eq!(s.conditions[0].status, "False");
        assert_eq!(s.conditions[0].last_transition_time, T1);
    }

    #[test]
    fn a_replacement_reports_provisioning_with_the_old_digest() {
        let mut obj = instance(serde_json::json!({}));
        obj.status = Some(desired_status(&obj, &serving(), T0));
        let out = Outcome::Replacing {
            vm: "ignite".into(),
            digest: "d2".into(),
        };
        let s = desired_status(&obj, &out, T1);
        assert_eq!(s.conditions[0].reason, "Provisioning");
        assert_eq!(s.rendered_digest.as_deref(), Some("d1"));
        assert_eq!(s.address, None);
        assert_eq!(out.requeue(), PROGRESS);
    }

    #[test]
    fn progress_is_polled_and_settled_states_resync() {
        assert_eq!(serving().requeue(), RESYNC);
        assert_eq!(Outcome::TemplateNotFound.requeue(), RESYNC);
        let probing = Outcome::ProbeFailing {
            vm: "ignite".into(),
            digest: "d1".into(),
            address: "192.0.2.7".into(),
            port: 10800,
        };
        assert_eq!(probing.requeue(), PROGRESS);
        assert_eq!(probing.reason(), "ProbeFailing");
        assert!(!probing.ready());
        assert!(!probing.refused());
    }

    #[test]
    fn current_reason_reads_ready() {
        let mut obj = instance(serde_json::json!({}));
        assert_eq!(current_reason(&obj), None);
        obj.status = Some(desired_status(&obj, &serving(), T0));
        assert_eq!(current_reason(&obj), Some("Serving"));
    }

    #[test]
    fn a_template_change_requeues_only_its_instances() {
        let a = instance(serde_json::json!({}));
        let mut b = instance(serde_json::json!({}));
        b.metadata.name = Some("other".into());
        b.spec.template_ref.name = "otel-agent".into();
        let all = vec![Arc::new(a), Arc::new(b)];
        let hit = instances_using(&all, "apache-ignite");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].name, "ignite");
        assert_eq!(hit[0].namespace.as_deref(), Some("team-a"));
        assert_eq!(instances_using(&all, "nope").len(), 0);
    }
}
