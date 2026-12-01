#!/usr/bin/env bash
# Copyright (c) 2026 Erick Bourgeois, quartier
# SPDX-License-Identifier: Apache-2.0
#
# Roadmap 03 (A3) live, the part kind can prove: kind runs no hypervisor (only banlieue's
# VirtualMachine CRD is installed, no banlieue controller), so no VM ever boots here, but
# everything up to the VM object is real. The controller, deployed from deploy/base, must
# report:
#   - an AppInstance naming a template that does not exist: Ready=False, TemplateNotFound;
#   - before the template's admission policy is installed (ADR-0012), the example's
#     instance and one with a value out of bounds: Ready=False, AdmissionPolicyMissing,
#     nothing built;
#   - once it is installed (examples/apache-ignite/admission-policy.yaml), the out-of-bounds
#     instance, stored before the policy existed: Ready=False, ValuesInvalid, and neither a
#     VirtualMachine nor a user-data Secret (the controller validates again whatever
#     admission did);
#   - the example's own AppInstance: Ready=False, Provisioning, with the Secret
#     <name>-userdata, the Role and RoleBinding <name>-userdata-reader granting banlieue's
#     controller `get` on it, and the VirtualMachine <name> referencing it, all owned by
#     the instance, the first three also by the VM. With a finalizer on the VM standing in
#     for banlieue's, deleting the instance leaves the Secret, Role and RoleBinding in
#     place while the VM terminates (banlieue's finalizer removal needs them); once the
#     finalizer goes, everything is garbage-collected;
# each at its generation, and never Ready.
# Usage: KUBECONFIG=<kind kubeconfig> dev/kind/e2e-reconcile.sh
set -euo pipefail

kubectl="kubectl"
template="examples/apache-ignite/apptemplate.yaml"
policy="examples/apache-ignite/admission-policy.yaml"
missing="dev/examples/empty-appinstance.yaml"
invalid="dev/examples/appinstance-invalid-values.yaml"
valid="examples/apache-ignite/appinstance.yaml"

fail() { echo "FAIL: $*"; $kubectl -n quartier-system logs deploy/quartier-controller --tail=80 || true; exit 1; }

$kubectl -n quartier-system rollout status deploy/quartier-controller --timeout=120s
# No policy yet: whatever an earlier run left is removed first.
$kubectl delete -f "$policy" --ignore-not-found >/dev/null
$kubectl apply -f "$template"
$kubectl apply -f "$missing" -f "$invalid" -f "$valid"
cleanup() {
  $kubectl delete -f "$missing" -f "$invalid" -f "$valid" --ignore-not-found --wait=false >/dev/null || true
  $kubectl delete -f "$policy" -f "$template" --ignore-not-found --wait=false >/dev/null || true
}
trap cleanup EXIT

# expect <name> <reason> [built]: waits for the instance's Ready reason, then checks the
# rest; without `built`, that nothing was built for it.
expect() {
  local name=$1 want=$2 built=${3:-} reason="" status observed generation message
  for _ in $(seq 1 60); do
    reason=$($kubectl -n default get appinstance "$name" -o jsonpath='{.status.conditions[?(@.type=="Ready")].reason}' 2>/dev/null || true)
    [ "$reason" = "$want" ] && break
    sleep 2
  done
  status=$($kubectl -n default get appinstance "$name" -o jsonpath='{.status.conditions[?(@.type=="Ready")].status}')
  message=$($kubectl -n default get appinstance "$name" -o jsonpath='{.status.conditions[?(@.type=="Ready")].message}')
  observed=$($kubectl -n default get appinstance "$name" -o jsonpath='{.status.observedGeneration}')
  generation=$($kubectl -n default get appinstance "$name" -o jsonpath='{.metadata.generation}')
  [ "$reason" = "$want" ] || fail "$name: Ready reason is '$reason' ($message), expected $want"
  [ "$status" = "False" ] || fail "$name: Ready is '$status', expected False"
  [ "$observed" = "$generation" ] || fail "$name: observedGeneration $observed, generation $generation"
  if [ -z "$built" ]; then
    if $kubectl -n default get virtualmachine.banlieue.io "$name" >/dev/null 2>&1; then
      fail "$name: a VirtualMachine exists for a refused instance"
    fi
    if $kubectl -n default get secret "$name-userdata" >/dev/null 2>&1; then
      fail "$name: a user-data Secret exists for a refused instance"
    fi
  fi
  echo "PASS: AppInstance $name at generation $generation, Ready=False ($reason): $message"
}

expect empty TemplateNotFound
expect invalid-values AdmissionPolicyMissing
expect orders-cache AdmissionPolicyMissing

$kubectl apply -f "$policy"
expect invalid-values ValuesInvalid

# The refused value never reaches status: messages name the parameter and the rule.
if $kubectl -n default get appinstance invalid-values -o jsonpath='{.status}' | grep -q 999999; then
  fail "invalid-values: the refused value appears in status"
fi
echo "PASS: the refused value is not echoed in status"

# The valid instance: built up to the VM, which never becomes Ready in kind.
expect orders-cache Provisioning built
uid=$($kubectl -n default get appinstance orders-cache -o jsonpath='{.metadata.uid}')
digest=$($kubectl -n default get appinstance orders-cache -o jsonpath='{.status.renderedDigest}')
vm_owner=$($kubectl -n default get virtualmachine.banlieue.io orders-cache -o jsonpath='{.metadata.ownerReferences[?(@.controller==true)].uid}')
vm_digest=$($kubectl -n default get virtualmachine.banlieue.io orders-cache -o jsonpath='{.metadata.annotations.quartier\.io/rendered-digest}')
vm_secret=$($kubectl -n default get virtualmachine.banlieue.io orders-cache -o jsonpath='{.spec.userData.secretRef.name}/{.spec.userData.secretRef.key}')
secret_owner=$($kubectl -n default get secret orders-cache-userdata -o jsonpath='{.metadata.ownerReferences[?(@.controller==true)].uid}')
userdata=$($kubectl -n default get secret orders-cache-userdata -o jsonpath='{.data.userdata}' | base64 -d)
role_owner=$($kubectl -n default get role orders-cache-userdata-reader -o jsonpath='{.metadata.ownerReferences[?(@.controller==true)].uid}')
role_grant=$($kubectl -n default get role orders-cache-userdata-reader -o jsonpath='{.rules[0].resourceNames[0]}/{.rules[0].verbs[0]}')
binding_owner=$($kubectl -n default get rolebinding orders-cache-userdata-reader -o jsonpath='{.metadata.ownerReferences[?(@.controller==true)].uid}')
binding_subject=$($kubectl -n default get rolebinding orders-cache-userdata-reader -o jsonpath='{.subjects[0].namespace}/{.subjects[0].name}')
[ "$role_owner" = "$uid" ] && [ "$binding_owner" = "$uid" ] || fail "orders-cache: the reader Role or RoleBinding is not owned by the instance"
[ "$role_grant" = "orders-cache-userdata/get" ] || fail "orders-cache: the reader Role grants '$role_grant'"
[ "$binding_subject" = "banlieue-system/banlieue-controller" ] || fail "orders-cache: the reader RoleBinding binds '$binding_subject'"
[ "$vm_owner" = "$uid" ] || fail "orders-cache: the VirtualMachine is not owned by the instance"
[ "$secret_owner" = "$uid" ] || fail "orders-cache: the user-data Secret is not owned by the instance"
[ "$vm_secret" = "orders-cache-userdata/userdata" ] || fail "orders-cache: the VirtualMachine references '$vm_secret'"
[ -n "$digest" ] && [ "$vm_digest" = "$digest" ] || fail "orders-cache: VM digest '$vm_digest', status digest '$digest'"
[ "${userdata:0:13}" = "#cloud-config" ] || fail "orders-cache: the user-data Secret does not hold cloud-config"
echo "PASS: orders-cache built: Secret, reader Role and RoleBinding, VirtualMachine, all owned, digest $digest"

# Every object that grants banlieue's controller `get` on the Secret is also owned by
# the VM, so it outlives the VM.
vm_uid=$($kubectl -n default get virtualmachine.banlieue.io orders-cache -o jsonpath='{.metadata.uid}')
for kind_name in secret/orders-cache-userdata role/orders-cache-userdata-reader rolebinding/orders-cache-userdata-reader; do
  refs=$($kubectl -n default get "$kind_name" -o jsonpath='{range .metadata.ownerReferences[*]}{.kind}:{.uid}:{.controller} {end}')
  case "$refs" in
    *"AppInstance:$uid:true"*"VirtualMachine:$vm_uid:false"*) ;;
    *) fail "orders-cache: $kind_name owner references are '$refs'" ;;
  esac
done
echo "PASS: the user-data Secret, Role and RoleBinding are owned by the instance and the VM"

# kind runs no banlieue controller: a finalizer stands in for banlieue.io/virtualmachine.
$kubectl -n default patch virtualmachine.banlieue.io orders-cache --type=merge -p '{"metadata":{"finalizers":["test.quartier.io/hold"]}}' >/dev/null
$kubectl -n default delete appinstance orders-cache --wait=true --timeout=60s
for _ in $(seq 1 30); do
  deleting=$($kubectl -n default get virtualmachine.banlieue.io orders-cache -o jsonpath='{.metadata.deletionTimestamp}' 2>/dev/null || true)
  [ -n "$deleting" ] && break
  sleep 2
done
[ -n "$deleting" ] || fail "orders-cache: the VirtualMachine was not marked for deletion with its instance"
sleep 5 # give the garbage collector time to (wrongly) remove the grant
for kind_name in secret/orders-cache-userdata role/orders-cache-userdata-reader rolebinding/orders-cache-userdata-reader; do
  $kubectl -n default get "$kind_name" >/dev/null 2>&1 || fail "orders-cache: $kind_name went before the terminating VM"
done
echo "PASS: while the VM terminates, its user-data Secret, Role and RoleBinding remain"

$kubectl -n default patch virtualmachine.banlieue.io orders-cache --type=merge -p '{"metadata":{"finalizers":null}}' >/dev/null
for _ in $(seq 1 30); do
  if ! $kubectl -n default get virtualmachine.banlieue.io orders-cache >/dev/null 2>&1 &&
     ! $kubectl -n default get secret orders-cache-userdata >/dev/null 2>&1 &&
     ! $kubectl -n default get role orders-cache-userdata-reader >/dev/null 2>&1 &&
     ! $kubectl -n default get rolebinding orders-cache-userdata-reader >/dev/null 2>&1; then
    echo "PASS: once the VM is gone, its Secret, Role and RoleBinding are garbage-collected"
    exit 0
  fi
  sleep 2
done
fail "orders-cache: the VirtualMachine, Secret, Role or RoleBinding outlived the instance and the VM"
