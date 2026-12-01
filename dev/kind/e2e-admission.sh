#!/usr/bin/env bash
# Copyright (c) 2026 Erick Bourgeois, quartier
# SPDX-License-Identifier: Apache-2.0
#
# Roadmap 01 (A1) live: the admission half of "validate twice" (ADR-0012). With the
# example template and its generated policy (examples/apache-ignite/admission-policy.yaml)
# installed, the API server itself must:
#   - type-check every CEL expression against the AppInstance schema without a warning;
#   - refuse every case in dev/examples/apache-ignite-invalid-values.json on create, with
#     the denial the case names and without echoing the refused value (the same cases the
#     validator refuses in crates/quartier-cli's unit tests);
#   - refuse an update that makes a stored instance invalid;
#   - admit the example's own instance;
#   - refuse a templateRef.name that is not an object name (the CRD schema).
# Usage: KUBECONFIG=<kind kubeconfig> dev/kind/e2e-admission.sh
set -euo pipefail

kubectl="kubectl"
template="examples/apache-ignite/apptemplate.yaml"
policy="examples/apache-ignite/admission-policy.yaml"
valid="examples/apache-ignite/appinstance.yaml"
cases="dev/examples/apache-ignite-invalid-values.json"
policy_name="quartier-template-apache-ignite"
ns="default"

fail() { echo "FAIL: $*"; exit 1; }
command -v jq >/dev/null || fail "jq is required"

$kubectl apply -f "$template" -f "$policy"
cleanup() {
  $kubectl -n "$ns" delete appinstance -l test.quartier.io/suite=admission --ignore-not-found --wait=false >/dev/null || true
  $kubectl -n "$ns" delete -f "$valid" --ignore-not-found --wait=false >/dev/null || true
  $kubectl delete -f "$policy" -f "$template" --ignore-not-found --wait=false >/dev/null || true
}
trap cleanup EXIT

# instance <name> <values JSON>: an AppInstance of the example template, as JSON.
instance() {
  jq -n --arg name "$1" --arg ns "$ns" --argjson values "$2" \
    --arg template "$(jq -r .template "$cases")" --arg version "$(jq -r .version "$cases")" '{
      apiVersion: "quartier.io/v1alpha1", kind: "AppInstance",
      metadata: { name: $name, namespace: $ns, labels: { "test.quartier.io/suite": "admission" } },
      spec: { templateRef: { name: $template, version: $version }, values: $values }
    }'
}

# The API server loads a new policy asynchronously: wait until it denies a known-bad case.
probe=$(instance adm-probe '{"heapMiB": 999999}')
for _ in $(seq 1 60); do
  if ! echo "$probe" | $kubectl create --dry-run=server -f - >/dev/null 2>&1; then break; fi
  sleep 2
done
echo "$probe" | $kubectl create --dry-run=server -f - >/dev/null 2>&1 && fail "the policy never took effect"

warnings=$($kubectl get validatingadmissionpolicy "$policy_name" -o jsonpath='{.status.typeChecking.expressionWarnings}')
[ -z "$warnings" ] || fail "$policy_name: type-checking warnings: $warnings"
echo "PASS: $policy_name is in force and type-checks against the AppInstance schema"

count=$(jq '.cases | length' "$cases")
for i in $(seq 0 $((count - 1))); do
  name=$(jq -r ".cases[$i].name" "$cases")
  values=$(jq -c ".cases[$i].values" "$cases")
  want=$(jq -r ".cases[$i].admission" "$cases")
  if err=$(instance "adm-$name" "$values" | $kubectl create -f - 2>&1); then
    fail "$name: admitted"
  fi
  case "$err" in
    *"$policy_name"*"$want"*) ;;
    *) fail "$name: denied, but not by $policy_name with '$want': $err" ;;
  esac
  # The denial names the rule, never the value.
  while IFS= read -r leaf; do
    [ ${#leaf} -ge 5 ] || continue
    case "$err" in *"$leaf"*) fail "$name: the denial echoes the refused value" ;; esac
  done < <(jq -r ".cases[$i].values | .. | scalars | tostring" "$cases")
  echo "PASS: $name refused at admission: $want"
done

$kubectl apply -f "$valid"
echo "PASS: the example instance is admitted"
if err=$($kubectl -n "$ns" patch appinstance orders-cache --type=merge -p '{"spec":{"values":{"walMode":"SYNC"}}}' 2>&1); then
  fail "an update to an invalid value was admitted"
fi
case "$err" in
  *"$policy_name"*"parameter walMode"*) echo "PASS: an update to an invalid value is refused" ;;
  *) fail "the invalid update was denied, but not by $policy_name: $err" ;;
esac

if err=$(instance adm-bad-ref '{}' | jq '.spec.templateRef.name = "../secrets"' | $kubectl create -f - 2>&1); then
  fail "a templateRef.name that is no object name was admitted"
fi
case "$err" in
  *"spec.templateRef.name"*) echo "PASS: a templateRef.name that is no object name is refused by the schema" ;;
  *) fail "the bad templateRef.name was denied for another reason: $err" ;;
esac
