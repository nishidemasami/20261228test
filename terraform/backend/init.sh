#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 3 || ! $1 =~ ^(develop|release)$ || ! $2 =~ ^[a-z][a-z0-9-]*$ || ! $3 =~ ^(api|gallery|review)$ ]]; then
  echo "Usage: $0 <develop|release> <service-name> <api|gallery|review>" >&2
  exit 1
fi

stage=$1
service=$2
root=$3
: "${AWS_REGION:?Set AWS_REGION to the state bucket region}"
if [[ ${TF_WORKSPACE:-default} != default ]]; then
  echo "Only the default Terraform workspace is supported." >&2
  exit 1
fi
if [[ $root != gallery && ${TF_VAR_stage:-$stage} != "$stage" ]]; then
  echo "TF_VAR_stage must match the backend stage." >&2
  exit 1
fi

if [[ $root != gallery && ${TF_VAR_service_name:-$service} != "$service" ]]; then
  echo "TF_VAR_service_name must match the backend service." >&2
  exit 1
fi

cd "$(dirname "$0")/../$root"
workspace_file="${TF_DATA_DIR:-.terraform}/environment"
if [[ -f $workspace_file && $(<"$workspace_file") != default ]]; then
  echo "Select the default Terraform workspace before initialization." >&2
  exit 1
fi

bucket=$(aws ssm get-parameter --region "$AWS_REGION" \
  --name "/$stage/$service/terraform/StateBucketName" \
  --query Parameter.Value --output text)
if [[ -z $bucket || $bucket == None ]]; then
  echo "Missing state bucket name." >&2
  exit 1
fi

terraform init -input=false -lockfile=readonly \
  -backend-config="bucket=$bucket" \
  -backend-config="region=$AWS_REGION" \
  -backend-config="key=$stage/$root/terraform.tfstate" \
  -backend-config="workspace_key_prefix=$stage/$root/workspaces"
