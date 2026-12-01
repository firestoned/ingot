// Copyright (c) 2026 Erick Bourgeois, quartier
// SPDX-License-Identifier: Apache-2.0

//! The core objects the controller writes for an instance, built as pure values: the
//! user-data Secret, the Role and `RoleBinding` that let banlieue's controller read it, and
//! the connection Secret. All are owned by the instance, so garbage collection deletes
//! them with it.
//!
//! The user-data Secret, Role and `RoleBinding` also carry a plain owner reference to the
//! current VM ([`owner_refs`]): banlieue's finalizer removal on that VM is a VM write its
//! admission policy refuses unless banlieue's controller can still `get` the Secret, so
//! these three must outlive the VM, and garbage collection keeps a dependent until every
//! owner is gone.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use k8s_openapi::ByteString;
use k8s_openapi::api::core::v1::Secret;
use k8s_openapi::api::rbac::v1::{PolicyRule, Role, RoleBinding, RoleRef, Subject};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{ObjectMeta, OwnerReference};

use crate::decide::USER_DATA_KEY;

/// The owner references of an object that must outlive the VM: the instance's controller
/// reference, always first, then a plain one to the current VM once its uid is known
/// (see [`quartier_banlieue::vm_owner`]). A reference to an earlier VM is never carried:
/// server-side apply drops it, since this list is the whole of the field manager's intent.
pub fn owner_refs(owner: &OwnerReference, vm: Option<&OwnerReference>) -> Vec<OwnerReference> {
    std::iter::once(owner.clone()).chain(vm.cloned()).collect()
}

fn metadata(
    namespace: &str,
    name: &str,
    instance: &str,
    owners: Vec<OwnerReference>,
) -> ObjectMeta {
    ObjectMeta {
        name: Some(name.to_owned()),
        namespace: Some(namespace.to_owned()),
        labels: Some(quartier_banlieue::managed_labels(instance)),
        owner_references: Some(owners),
        ..ObjectMeta::default()
    }
}

fn secret(
    namespace: &str,
    name: &str,
    instance: &str,
    owners: Vec<OwnerReference>,
    data: BTreeMap<String, ByteString>,
) -> Secret {
    Secret {
        metadata: metadata(namespace, name, instance, owners),
        type_: Some("Opaque".to_owned()),
        data: Some(data),
        ..Secret::default()
    }
}

/// The Secret `<instance>-userdata` holding the rendered user-data under
/// [`USER_DATA_KEY`], which the VM references. A Secret rather than a `ConfigMap`: rendered
/// user-data may carry credentials a template derives.
pub fn user_data_secret(
    namespace: &str,
    instance: &str,
    owner: &OwnerReference,
    vm: Option<&OwnerReference>,
    user_data: &str,
) -> Secret {
    secret(
        namespace,
        &crate::decide::user_data_secret_name(instance),
        instance,
        owner_refs(owner, vm),
        BTreeMap::from([(
            USER_DATA_KEY.to_owned(),
            ByteString(user_data.as_bytes().to_vec()),
        )]),
    )
}

/// The Secret `<instance>-connection` with what a client needs to connect (see
/// [`crate::decide::connection_data`]).
pub fn connection_secret(
    namespace: &str,
    instance: &str,
    owner: &OwnerReference,
    data: &BTreeMap<String, String>,
) -> Secret {
    secret(
        namespace,
        &crate::decide::connection_secret_name(instance),
        instance,
        vec![owner.clone()],
        data.iter()
            .map(|(k, v)| (k.clone(), ByteString(v.as_bytes().to_vec())))
            .collect(),
    )
}

/// The banlieue controller's `ServiceAccount`, as `namespace/name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceAccountRef {
    /// Its namespace.
    pub namespace: String,
    /// Its name.
    pub name: String,
}

/// banlieue's own install: `banlieue-system/banlieue-controller`.
pub const DEFAULT_BANLIEUE_CONTROLLER_SA: &str = "banlieue-system/banlieue-controller";

impl Default for ServiceAccountRef {
    fn default() -> Self {
        Self {
            namespace: "banlieue-system".to_owned(),
            name: "banlieue-controller".to_owned(),
        }
    }
}

impl FromStr for ServiceAccountRef {
    type Err = String;

    /// Parses `namespace/name`, each a DNS-1123 label (lowercase alphanumerics and `-`,
    /// starting and ending alphanumeric, at most 63 characters).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let label = |p: &str| {
            !p.is_empty()
                && p.len() <= 63
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && !p.starts_with('-')
                && !p.ends_with('-')
        };
        match s.split_once('/') {
            Some((namespace, name)) if label(namespace) && label(name) => Ok(Self {
                namespace: namespace.to_owned(),
                name: name.to_owned(),
            }),
            _ => Err(format!(
                "a ServiceAccount is namespace/name, each a DNS-1123 label, not {s:?}"
            )),
        }
    }
}

impl fmt::Display for ServiceAccountRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.namespace, self.name)
    }
}

/// The Role `<instance>-userdata-reader`: `get` on the one Secret `<instance>-userdata`,
/// by name, and nothing else.
///
/// Why it exists: banlieue v0.6.1's `ValidatingAdmissionPolicy`
/// `banlieue-virtualmachine-userdata-authorization` refuses every write to a
/// `VirtualMachine` (banlieue's own status and finalizer writes included) unless the writer
/// may `get` the Secret its `spec.userData.secretRef` names. quartier holds that grant itself;
/// this Role, bound to banlieue's controller, is the per-object grant banlieue's tenant
/// pattern uses. A cleaner grant (banlieue reading user-data on its own authority) belongs
/// in banlieue's contract, roadmap 07 (B1).
pub fn user_data_reader_role(
    namespace: &str,
    instance: &str,
    owner: &OwnerReference,
    vm: Option<&OwnerReference>,
) -> Role {
    Role {
        metadata: metadata(
            namespace,
            &crate::decide::user_data_reader_name(instance),
            instance,
            owner_refs(owner, vm),
        ),
        rules: Some(vec![PolicyRule {
            api_groups: Some(vec![String::new()]),
            resources: Some(vec!["secrets".to_owned()]),
            resource_names: Some(vec![crate::decide::user_data_secret_name(instance)]),
            verbs: vec!["get".to_owned()],
            ..PolicyRule::default()
        }]),
    }
}

/// The `RoleBinding` `<instance>-userdata-reader`, granting [`user_data_reader_role`] to
/// banlieue's controller `sa`.
pub fn user_data_reader_binding(
    namespace: &str,
    instance: &str,
    owner: &OwnerReference,
    vm: Option<&OwnerReference>,
    sa: &ServiceAccountRef,
) -> RoleBinding {
    let name = crate::decide::user_data_reader_name(instance);
    RoleBinding {
        metadata: metadata(namespace, &name, instance, owner_refs(owner, vm)),
        role_ref: RoleRef {
            api_group: Some("rbac.authorization.k8s.io".to_owned()),
            kind: "Role".to_owned(),
            name,
        },
        subjects: Some(vec![Subject {
            kind: "ServiceAccount".to_owned(),
            name: sa.name.clone(),
            namespace: Some(sa.namespace.clone()),
            ..Subject::default()
        }]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reader_role_grants_get_on_the_one_secret() {
        let r = user_data_reader_role("team-a", "ignite", &owner(), None);
        assert_eq!(r.metadata.name.as_deref(), Some("ignite-userdata-reader"));
        assert_eq!(r.metadata.namespace.as_deref(), Some("team-a"));
        assert_eq!(r.metadata.owner_references, Some(vec![owner()]));
        assert_eq!(
            r.metadata.labels.as_ref().unwrap()[quartier_banlieue::LABEL_MANAGED_BY],
            "quartier"
        );
        let rules = r.rules.unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].api_groups, Some(vec![String::new()]));
        assert_eq!(rules[0].resources, Some(vec!["secrets".to_owned()]));
        assert_eq!(
            rules[0].resource_names,
            Some(vec!["ignite-userdata".to_owned()])
        );
        assert_eq!(rules[0].verbs, ["get"]);
    }

    #[test]
    fn the_reader_binding_names_the_role_and_banlieues_controller() {
        let sa = ServiceAccountRef::default();
        let b = user_data_reader_binding("team-a", "ignite", &owner(), None, &sa);
        assert_eq!(b.metadata.name.as_deref(), Some("ignite-userdata-reader"));
        assert_eq!(b.metadata.owner_references, Some(vec![owner()]));
        assert_eq!(b.role_ref.kind, "Role");
        assert_eq!(b.role_ref.name, "ignite-userdata-reader");
        assert_eq!(
            b.role_ref.api_group.as_deref(),
            Some("rbac.authorization.k8s.io")
        );
        let subjects = b.subjects.unwrap();
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].kind, "ServiceAccount");
        assert_eq!(subjects[0].name, "banlieue-controller");
        assert_eq!(subjects[0].namespace.as_deref(), Some("banlieue-system"));
        let v = serde_json::to_value(user_data_reader_role("team-a", "ignite", &owner(), None))
            .unwrap();
        assert_eq!(v["apiVersion"], "rbac.authorization.k8s.io/v1");
        assert_eq!(v["kind"], "Role");
    }

    #[test]
    fn a_service_account_parses_and_round_trips() {
        let sa: ServiceAccountRef = DEFAULT_BANLIEUE_CONTROLLER_SA.parse().unwrap();
        assert_eq!(sa, ServiceAccountRef::default());
        assert_eq!(sa.to_string(), DEFAULT_BANLIEUE_CONTROLLER_SA);
        let other: ServiceAccountRef = "vm-system/vm-ctl-2".parse().unwrap();
        assert_eq!(other.namespace, "vm-system");
        assert_eq!(other.name, "vm-ctl-2");
    }

    #[test]
    fn a_malformed_service_account_is_refused() {
        for bad in [
            "",
            "banlieue-controller",
            "/banlieue-controller",
            "banlieue-system/",
            "a/b/c",
            "Banlieue/controller",
            "-ns/name",
            "ns/name-",
            "ns/na_me",
            &format!("ns/{}", "a".repeat(64)),
        ] {
            assert!(bad.parse::<ServiceAccountRef>().is_err(), "{bad:?}");
        }
    }

    fn owner() -> OwnerReference {
        OwnerReference {
            api_version: "quartier.io/v1alpha1".into(),
            kind: "AppInstance".into(),
            name: "ignite".into(),
            uid: "u-1".into(),
            controller: Some(true),
            block_owner_deletion: Some(true),
        }
    }

    fn vm() -> OwnerReference {
        OwnerReference {
            api_version: "banlieue.io/v1alpha1".into(),
            kind: "VirtualMachine".into(),
            name: "ignite".into(),
            uid: "vm-1".into(),
            controller: Some(false),
            block_owner_deletion: Some(false),
        }
    }

    #[test]
    fn the_vm_is_a_second_owner_once_its_uid_is_known() {
        let sa = ServiceAccountRef::default();
        // Only the owner references leave each object, labelled by a literal: nothing taken
        // from the user-data Secret is ever formatted into a message (rules/testing.md).
        let objects = |v: Option<&OwnerReference>| {
            [
                (
                    "user-data Secret",
                    user_data_secret("team-a", "ignite", &owner(), v, "x")
                        .metadata
                        .owner_references,
                ),
                (
                    "reader Role",
                    user_data_reader_role("team-a", "ignite", &owner(), v)
                        .metadata
                        .owner_references,
                ),
                (
                    "reader RoleBinding",
                    user_data_reader_binding("team-a", "ignite", &owner(), v, &sa)
                        .metadata
                        .owner_references,
                ),
            ]
        };
        // assert!, not assert_eq!: a failure prints the label only, never the values.
        for (what, refs) in objects(Some(&vm())) {
            let refs = refs.unwrap_or_default();
            assert!(refs == [owner(), vm()], "{what}: instance and VM owners");
            let controllers: Vec<_> = refs.iter().filter(|r| r.controller == Some(true)).collect();
            assert!(
                controllers == [&owner()],
                "{what}: the instance is the one controller"
            );
        }
        for (what, refs) in objects(None) {
            assert!(
                refs.unwrap_or_default() == [owner()],
                "{what}: the instance is the only owner"
            );
        }
    }

    #[test]
    fn the_connection_secret_is_owned_by_the_instance_only() {
        let s = connection_secret("team-a", "ignite", &owner(), &BTreeMap::new());
        assert_eq!(s.metadata.owner_references, Some(vec![owner()]));
    }

    #[test]
    fn the_user_data_secret_is_opaque_owned_and_keyed() {
        let s = user_data_secret("team-a", "ignite", &owner(), None, "#cloud-config\n");
        assert_eq!(s.metadata.name.as_deref(), Some("ignite-userdata"));
        assert_eq!(s.metadata.namespace.as_deref(), Some("team-a"));
        assert_eq!(s.type_.as_deref(), Some("Opaque"));
        assert_eq!(s.metadata.owner_references, Some(vec![owner()]));
        let labels = s.metadata.labels.as_ref().unwrap();
        assert_eq!(labels[quartier_banlieue::LABEL_MANAGED_BY], "quartier");
        assert_eq!(labels[quartier_banlieue::LABEL_INSTANCE], "ignite");
        let data = s.data.as_ref().unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data["userdata"].0, b"#cloud-config\n");
        assert!(s.string_data.is_none());
    }

    #[test]
    fn the_apply_body_names_its_kind() {
        let s = user_data_secret("team-a", "ignite", &owner(), None, "x");
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["apiVersion"], "v1");
        assert_eq!(v["kind"], "Secret");
    }

    #[test]
    fn the_connection_secret_carries_its_data() {
        let data = BTreeMap::from([
            ("host".to_owned(), "192.0.2.7".to_owned()),
            ("port".to_owned(), "10800".to_owned()),
        ]);
        let s = connection_secret("team-a", "ignite", &owner(), &data);
        assert_eq!(s.metadata.name.as_deref(), Some("ignite-connection"));
        let d = s.data.as_ref().unwrap();
        assert_eq!(d["host"].0, b"192.0.2.7");
        assert_eq!(d["port"].0, b"10800");
    }
}
