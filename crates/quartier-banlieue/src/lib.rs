// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! A typed client for banlieue's `VirtualMachine` API (`banlieue.io/v1alpha1`).
//!
//! quartier depends on banlieue and never the other way round (ADR-0002): banlieue stays
//! generic and learns nothing about applications. This crate is the only place in quartier
//! that knows banlieue's types. It has two halves:
//!
//! - pure builders and readers ([`build_vm`], [`observe`], [`is_current`],
//!   [`preferred_address`]), unit-tested without a cluster;
//! - [`VmClient`], a thin shell that gets, server-side applies (field manager
//!   [`FIELD_MANAGER`]) and deletes `VirtualMachine`s.

use std::collections::BTreeMap;
use std::net::IpAddr;

use banlieue_api::banlieue::{
    MigrationPolicy, PlacementSpec, UserDataSpec, VirtualMachine, VirtualMachineSpec,
};
use banlieue_api::common::{
    KeySelector, LocalObjectReference, MachineAddress, MachineAddressType, PowerState,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::OwnerReference;
use kube::api::{Api, DeleteParams, Patch, PatchParams};
use kube::{Resource, ResourceExt};

pub use banlieue_api::banlieue::VirtualMachine as Vm;

/// The field manager every server-side apply from quartier uses.
pub const FIELD_MANAGER: &str = "quartier-controller";
/// The standard label naming the tool that manages an object.
pub const LABEL_MANAGED_BY: &str = "app.kubernetes.io/managed-by";
/// [`LABEL_MANAGED_BY`]'s value on everything quartier creates.
pub const MANAGED_BY: &str = "quartier";
/// The label naming the `AppInstance` an object belongs to.
pub const LABEL_INSTANCE: &str = "quartier.io/instance";
/// The annotation on a `VirtualMachine` recording the SHA-256 of the user-data it was
/// built from. A different digest means the VM is stale and is replaced.
pub const ANNOTATION_RENDERED_DIGEST: &str = "quartier.io/rendered-digest";
/// The label selector matching everything quartier manages, for the controller's watches.
pub const MANAGED_SELECTOR: &str = "app.kubernetes.io/managed-by=quartier";

/// Why a call to banlieue failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The Kubernetes API refused or failed a call.
    #[error("kubernetes: {0}")]
    Kube(#[from] kube::Error),
    /// A `VirtualMachine` to apply had no namespace or name.
    #[error("a VirtualMachine to apply needs a namespace and a name")]
    Unnamed,
}

/// The labels every object quartier creates for an instance carries.
pub fn managed_labels(instance: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        (LABEL_MANAGED_BY.to_owned(), MANAGED_BY.to_owned()),
        (LABEL_INSTANCE.to_owned(), instance.to_owned()),
    ])
}

/// An owner reference to `owner` that makes it the controller of the object carrying it:
/// `controller: true` and `blockOwnerDeletion: true`, so garbage collection removes the
/// object with its owner and a foreground delete of the owner waits for it. `None` when
/// `owner` has no name or uid (never the case for an object read from the API server).
pub fn controller_owner<K: Resource<DynamicType = ()>>(owner: &K) -> Option<OwnerReference> {
    owner.controller_owner_ref(&()).map(|r| OwnerReference {
        block_owner_deletion: Some(true),
        ..r
    })
}

/// A plain (non-controller) owner reference to `vm`: `controller: false`,
/// `blockOwnerDeletion: false`. An object that also carries it outlives the VM, because
/// garbage collection deletes a dependent only when every owner is gone. `None` when the
/// VM has no name or uid yet.
pub fn vm_owner(vm: &VirtualMachine) -> Option<OwnerReference> {
    vm.owner_ref(&()).map(|r| OwnerReference {
        controller: Some(false),
        block_owner_deletion: Some(false),
        ..r
    })
}

/// Everything needed to build one `VirtualMachine` for an instance. Names only: the
/// user-data itself lives in a Secret and is never part of the VM object.
#[derive(Clone, Debug, PartialEq)]
pub struct VmRequest {
    /// The VM's namespace, the instance's.
    pub namespace: String,
    /// The VM's name.
    pub name: String,
    /// The `AppInstance` it serves, for the [`LABEL_INSTANCE`] label.
    pub instance: String,
    /// The banlieue `VMClass`.
    pub class_name: String,
    /// The banlieue `VMImage`.
    pub image_name: String,
    /// The Secret in `namespace` holding the user-data.
    pub user_data_secret: String,
    /// The key in that Secret.
    pub user_data_key: String,
    /// The SHA-256 of the user-data, recorded as [`ANNOTATION_RENDERED_DIGEST`].
    pub rendered_digest: String,
    /// The owning `AppInstance` (see [`controller_owner`]).
    pub owner: OwnerReference,
}

/// The `VirtualMachine` for `req`, ready for a server-side apply: powered on, user-data by
/// Secret reference, owned by the instance, labelled and annotated as quartier's.
pub fn build_vm(req: &VmRequest) -> VirtualMachine {
    let mut vm = VirtualMachine::new(
        &req.name,
        VirtualMachineSpec {
            class_ref: LocalObjectReference {
                name: req.class_name.clone(),
            },
            image_ref: LocalObjectReference {
                name: req.image_name.clone(),
            },
            placement: PlacementSpec::default(),
            desired_power_state: PowerState::PoweredOn,
            user_data: Some(UserDataSpec {
                secret_ref: Some(KeySelector {
                    name: req.user_data_secret.clone(),
                    key: Some(req.user_data_key.clone()),
                }),
                config_map_ref: None,
            }),
            migration_policy: MigrationPolicy::default(),
            paused: false,
            network_overrides: Vec::new(),
            hardware_override: None,
            folder: None,
        },
    );
    vm.metadata.namespace = Some(req.namespace.clone());
    vm.metadata.labels = Some(managed_labels(&req.instance));
    vm.metadata.annotations = Some(BTreeMap::from([(
        ANNOTATION_RENDERED_DIGEST.to_owned(),
        req.rendered_digest.clone(),
    )]));
    vm.metadata.owner_references = Some(vec![req.owner.clone()]);
    vm
}

/// Whether an existing VM is the one `req` would build now: same user-data digest, class
/// and image. A VM that is not current is replaced, never patched in place, because
/// cloud-init reads user-data once, at first boot.
pub fn is_current(vm: &VirtualMachine, req: &VmRequest) -> bool {
    let digest = vm
        .annotations()
        .get(ANNOTATION_RENDERED_DIGEST)
        .map(String::as_str);
    digest == Some(req.rendered_digest.as_str())
        && vm.spec.class_ref.name == req.class_name
        && vm.spec.image_ref.name == req.image_name
}

/// What quartier reads from a `VirtualMachine`'s status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VmState {
    /// The VM's `Ready` condition is `True`.
    pub ready: bool,
    /// The `Ready` condition's reason, when there is one.
    pub reason: Option<String>,
    /// The address to reach the VM at, by [`preferred_address`].
    pub address: Option<String>,
    /// The power state the provider observed.
    pub power_state: Option<PowerState>,
    /// The VM is being deleted.
    pub deleting: bool,
}

/// Reads a `VirtualMachine`'s status.
pub fn observe(vm: &VirtualMachine) -> VmState {
    let status = vm.status.as_ref();
    let ready = status.and_then(|s| s.conditions.iter().find(|c| c.type_ == "Ready"));
    VmState {
        ready: ready.is_some_and(|c| c.status == "True"),
        reason: ready.map(|c| c.reason.clone()).filter(|r| !r.is_empty()),
        address: status.and_then(|s| preferred_address(&s.addresses)),
        power_state: status.and_then(|s| s.observed_power_state.clone()),
        deleting: vm.metadata.deletion_timestamp.is_some(),
    }
}

/// The address the controller and clients should use, in order of preference: an
/// internal IPv4, any internal IP, an external IPv4, any external IP, then an internal or
/// external DNS name. A bare `Hostname` is never chosen: nothing says it resolves.
pub fn preferred_address(addresses: &[MachineAddress]) -> Option<String> {
    let v4 = |a: &str| matches!(a.parse::<IpAddr>(), Ok(IpAddr::V4(_)));
    let ip = |a: &str| a.parse::<IpAddr>().is_ok();
    let any = |a: &str| !a.is_empty();
    let find = |t: MachineAddressType, accept: &dyn Fn(&str) -> bool| {
        addresses
            .iter()
            .find(|a| a.address_type == t && accept(&a.address))
    };
    find(MachineAddressType::InternalIP, &v4)
        .or_else(|| find(MachineAddressType::InternalIP, &ip))
        .or_else(|| find(MachineAddressType::ExternalIP, &v4))
        .or_else(|| find(MachineAddressType::ExternalIP, &ip))
        .or_else(|| find(MachineAddressType::InternalDNS, &any))
        .or_else(|| find(MachineAddressType::ExternalDNS, &any))
        .map(|a| a.address.clone())
}

/// Gets, applies and deletes banlieue `VirtualMachine`s.
#[derive(Clone)]
pub struct VmClient {
    client: kube::Client,
}

impl VmClient {
    /// A client over `client`'s connection and credentials.
    pub fn new(client: kube::Client) -> Self {
        Self { client }
    }

    fn api(&self, namespace: &str) -> Api<VirtualMachine> {
        Api::namespaced(self.client.clone(), namespace)
    }

    /// The VM `name` in `namespace`, or `None` when there is none.
    pub async fn get(&self, namespace: &str, name: &str) -> Result<Option<VirtualMachine>, Error> {
        Ok(self.api(namespace).get_opt(name).await?)
    }

    /// Server-side applies `vm` as [`FIELD_MANAGER`], forcing ownership of the fields it
    /// sets, and returns the object the API server now holds (status included).
    pub async fn apply(&self, vm: &VirtualMachine) -> Result<VirtualMachine, Error> {
        let (Some(namespace), Some(name)) =
            (vm.metadata.namespace.as_deref(), vm.meta().name.as_deref())
        else {
            return Err(Error::Unnamed);
        };
        let params = PatchParams::apply(FIELD_MANAGER).force();
        Ok(self
            .api(namespace)
            .patch(name, &params, &Patch::Apply(vm))
            .await?)
    }

    /// Deletes the VM `name` in `namespace`; a VM that is already gone is not an error.
    pub async fn delete(&self, namespace: &str, name: &str) -> Result<(), Error> {
        match self
            .api(namespace)
            .delete(name, &DeleteParams::default())
            .await
        {
            Ok(_) => Ok(()),
            Err(kube::Error::Api(status)) if status.is_not_found() => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use banlieue_api::banlieue::VirtualMachineStatus;
    use http::{Request, Response};
    use http_body_util::BodyExt as _;
    use k8s_openapi::apimachinery::pkg::apis::meta::v1::{Condition, Time};
    use kube::client::Body;

    use super::*;

    fn owner() -> OwnerReference {
        OwnerReference {
            api_version: "quartier.io/v1alpha1".into(),
            kind: "AppInstance".into(),
            name: "ignite".into(),
            uid: "5e0d0d6a-0000-4000-8000-000000000001".into(),
            controller: Some(true),
            block_owner_deletion: Some(true),
        }
    }

    fn request() -> VmRequest {
        VmRequest {
            namespace: "team-a".into(),
            name: "ignite".into(),
            instance: "ignite".into(),
            class_name: "small".into(),
            image_name: "debian-13".into(),
            user_data_secret: "ignite-userdata".into(),
            user_data_key: "userdata".into(),
            rendered_digest: "ab".repeat(32),
            owner: owner(),
        }
    }

    fn address(t: MachineAddressType, a: &str) -> MachineAddress {
        MachineAddress {
            address_type: t,
            address: a.into(),
        }
    }

    fn ready_condition(status: &str, reason: &str) -> Condition {
        Condition {
            type_: "Ready".into(),
            status: status.into(),
            reason: reason.into(),
            message: String::new(),
            observed_generation: None,
            last_transition_time: Time(k8s_openapi::jiff::Timestamp::UNIX_EPOCH),
        }
    }

    #[test]
    fn the_vm_references_its_user_data_secret_and_never_carries_it() {
        let vm = build_vm(&request());
        let secret = vm
            .spec
            .user_data
            .as_ref()
            .and_then(|u| u.secret_ref.as_ref())
            .expect("user-data by Secret reference");
        assert_eq!(secret.name, "ignite-userdata");
        assert_eq!(secret.key.as_deref(), Some("userdata"));
        assert!(vm.spec.user_data.as_ref().unwrap().config_map_ref.is_none());
        assert_eq!(vm.spec.user_data.as_ref().unwrap().validate(), Ok(()));
    }

    #[test]
    fn the_vm_is_named_owned_labelled_and_annotated() {
        let vm = build_vm(&request());
        assert_eq!(vm.metadata.name.as_deref(), Some("ignite"));
        assert_eq!(vm.metadata.namespace.as_deref(), Some("team-a"));
        assert_eq!(vm.spec.class_ref.name, "small");
        assert_eq!(vm.spec.image_ref.name, "debian-13");
        assert_eq!(vm.spec.desired_power_state, PowerState::PoweredOn);
        assert_eq!(vm.labels()[LABEL_MANAGED_BY], "quartier");
        assert_eq!(vm.labels()[LABEL_INSTANCE], "ignite");
        assert_eq!(
            vm.annotations()[ANNOTATION_RENDERED_DIGEST],
            "ab".repeat(32)
        );
        let refs = vm.owner_references();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].controller, Some(true));
        assert_eq!(refs[0].block_owner_deletion, Some(true));
    }

    #[test]
    fn the_apply_body_names_its_group_version_and_kind() {
        let body = serde_json::to_value(build_vm(&request())).expect("serializes");
        assert_eq!(body["apiVersion"], "banlieue.io/v1alpha1");
        assert_eq!(body["kind"], "VirtualMachine");
        assert!(body.get("status").is_none(), "an apply never sends status");
    }

    #[test]
    fn a_vm_with_another_digest_class_or_image_is_not_current() {
        let req = request();
        let vm = build_vm(&req);
        assert!(is_current(&vm, &req));

        let mut other = req.clone();
        other.rendered_digest = "cd".repeat(32);
        assert!(!is_current(&vm, &other));

        let mut other = req.clone();
        other.class_name = "large".into();
        assert!(!is_current(&vm, &other));

        let mut other = req.clone();
        other.image_name = "debian-14".into();
        assert!(!is_current(&vm, &other));

        let mut bare = vm.clone();
        bare.metadata.annotations = None;
        assert!(!is_current(&bare, &req), "no annotation is not current");
    }

    #[test]
    fn vm_owner_is_a_plain_reference_to_the_vm() {
        let mut vm = build_vm(&request());
        assert!(
            vm_owner(&vm).is_none(),
            "no uid before the API server saw it"
        );
        vm.metadata.uid = Some("vm-uid".into());
        let r = vm_owner(&vm).expect("named, with a uid");
        assert_eq!(r.api_version, "banlieue.io/v1alpha1");
        assert_eq!(r.kind, "VirtualMachine");
        assert_eq!(r.name, "ignite");
        assert_eq!(r.uid, "vm-uid");
        assert_eq!(r.controller, Some(false));
        assert_eq!(r.block_owner_deletion, Some(false));
    }

    #[test]
    fn controller_owner_blocks_owner_deletion() {
        let mut vm = build_vm(&request());
        vm.metadata.uid = Some("u-1".into());
        let r = controller_owner(&vm).expect("named, with a uid");
        assert_eq!(r.kind, "VirtualMachine");
        assert_eq!(r.uid, "u-1");
        assert_eq!(r.controller, Some(true));
        assert_eq!(r.block_owner_deletion, Some(true));

        vm.metadata.uid = None;
        assert!(controller_owner(&vm).is_none());
    }

    #[test]
    fn an_internal_ipv4_is_preferred() {
        let addrs = [
            address(MachineAddressType::Hostname, "vm-1"),
            address(MachineAddressType::ExternalIP, "203.0.113.7"),
            address(MachineAddressType::InternalIP, "2001:db8::7"),
            address(MachineAddressType::InternalIP, "192.0.2.7"),
        ];
        assert_eq!(preferred_address(&addrs).as_deref(), Some("192.0.2.7"));
    }

    #[test]
    fn address_preference_falls_back_in_order() {
        let v6 = [
            address(MachineAddressType::ExternalIP, "203.0.113.7"),
            address(MachineAddressType::InternalIP, "2001:db8::7"),
        ];
        assert_eq!(preferred_address(&v6).as_deref(), Some("2001:db8::7"));

        let external = [
            address(MachineAddressType::ExternalIP, "2001:db8::7"),
            address(MachineAddressType::ExternalIP, "203.0.113.7"),
        ];
        assert_eq!(preferred_address(&external).as_deref(), Some("203.0.113.7"));

        let dns = [
            address(MachineAddressType::Hostname, "vm-1"),
            address(MachineAddressType::InternalDNS, "vm-1.home.example"),
        ];
        assert_eq!(
            preferred_address(&dns).as_deref(),
            Some("vm-1.home.example")
        );

        let hostname_only = [address(MachineAddressType::Hostname, "vm-1")];
        assert_eq!(preferred_address(&hostname_only), None);

        let garbage = [address(MachineAddressType::InternalIP, "not-an-ip")];
        assert_eq!(preferred_address(&garbage), None);
        assert_eq!(preferred_address(&[]), None);
    }

    #[test]
    fn observe_reads_ready_address_and_power() {
        let mut vm = build_vm(&request());
        assert_eq!(observe(&vm), VmState::default(), "no status yet");

        vm.status = Some(VirtualMachineStatus {
            addresses: vec![address(MachineAddressType::InternalIP, "192.0.2.7")],
            observed_power_state: Some(PowerState::PoweredOn),
            conditions: vec![ready_condition("True", "Running")],
            ..VirtualMachineStatus::default()
        });
        let s = observe(&vm);
        assert!(s.ready);
        assert_eq!(s.reason.as_deref(), Some("Running"));
        assert_eq!(s.address.as_deref(), Some("192.0.2.7"));
        assert_eq!(s.power_state, Some(PowerState::PoweredOn));
        assert!(!s.deleting);

        vm.status.as_mut().unwrap().conditions = vec![ready_condition("False", "Provisioning")];
        vm.metadata.deletion_timestamp = Some(Time(k8s_openapi::jiff::Timestamp::UNIX_EPOCH));
        let s = observe(&vm);
        assert!(!s.ready);
        assert_eq!(s.reason.as_deref(), Some("Provisioning"));
        assert!(s.deleting);
    }

    /// What the fake API server saw: method, URI and content type, body.
    type Seen = std::sync::Arc<std::sync::Mutex<Vec<(String, String, serde_json::Value)>>>;

    /// A fake API server: records each request, answers with `respond`.
    fn fake(
        respond: impl Fn(&str, &str, &serde_json::Value) -> (u16, serde_json::Value) + Send + 'static,
    ) -> (VmClient, Seen) {
        let seen: Seen = std::sync::Arc::default();
        let log = std::sync::Arc::clone(&seen);
        let (svc, mut handle) = tower_test::mock::pair::<Request<Body>, Response<Body>>();
        tokio::spawn(async move {
            while let Some((req, send)) = handle.next_request().await {
                let method = req.method().as_str().to_owned();
                let uri = req.uri().to_string();
                let content_type = req
                    .headers()
                    .get(http::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_owned();
                let bytes = req.into_body().collect().await.unwrap().to_bytes();
                let body: serde_json::Value =
                    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
                let (code, answer) = respond(&method, &uri, &body);
                log.lock()
                    .unwrap()
                    .push((method, format!("{uri} {content_type}"), body));
                send.send_response(
                    Response::builder()
                        .status(code)
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::to_vec(&answer).unwrap()))
                        .unwrap(),
                );
            }
        });
        (VmClient::new(kube::Client::new(svc, "default")), seen)
    }

    #[tokio::test]
    async fn apply_is_a_forced_server_side_apply_as_quartier() {
        let (client, seen) = fake(|_, _, body| {
            let mut answer = body.clone();
            answer["metadata"]["uid"] = "vm-uid".into();
            answer["status"] = serde_json::json!({
                "addresses": [{ "type": "InternalIP", "address": "192.0.2.7" }],
            });
            (200, answer)
        });
        let applied = client.apply(&build_vm(&request())).await.expect("applies");
        assert_eq!(observe(&applied).address.as_deref(), Some("192.0.2.7"));

        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        let (method, target, body) = &seen[0];
        assert_eq!(method, "PATCH");
        assert!(
            target.starts_with(
                "/apis/banlieue.io/v1alpha1/namespaces/team-a/virtualmachines/ignite?"
            ),
            "{target}"
        );
        assert!(
            target.contains("fieldManager=quartier-controller"),
            "{target}"
        );
        assert!(target.contains("force=true"), "{target}");
        assert!(target.ends_with("application/apply-patch+yaml"), "{target}");
        assert_eq!(
            body["spec"]["userData"]["secretRef"]["name"],
            "ignite-userdata"
        );
    }

    #[tokio::test]
    async fn apply_refuses_an_unnamed_vm_without_a_call() {
        let (client, seen) = fake(|_, _, _| (500, serde_json::Value::Null));
        let mut vm = build_vm(&request());
        vm.metadata.namespace = None;
        assert!(matches!(client.apply(&vm).await, Err(Error::Unnamed)));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn get_and_delete_treat_not_found_as_absent() {
        let not_found = serde_json::json!({
            "kind": "Status", "apiVersion": "v1", "status": "Failure",
            "reason": "NotFound", "code": 404, "message": "not found",
        });
        let (client, seen) = fake(move |_, _, _| (404, not_found.clone()));
        assert!(
            client
                .get("team-a", "ignite")
                .await
                .expect("gets")
                .is_none()
        );
        client.delete("team-a", "ignite").await.expect("deletes");
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].0, "GET");
        assert_eq!(seen[1].0, "DELETE");
    }
}
