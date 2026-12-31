#!/usr/bin/env bash
# Pinned Linux x86_64 releases. Verify the archive before unpacking.
set -euo pipefail
tools="$PWD/target/pages/tools"
mkdir -p "$tools/liquibase"

download() {
  curl --fail --silent --show-error --location --retry 3 \
    "https://github.com/$1" -o "$tools/archive.tar.gz"
  echo "$2  $tools/archive.tar.gz" | sha256sum --check
}

download terraform-docs/terraform-docs/releases/download/v0.25.1/terraform-docs-v0.25.1-linux-amd64.tar.gz \
  246f1a3211c9dbbed4c4af82b856dbd40acda78816ac8cdb5203c2869b659c76
tar -xzf "$tools/archive.tar.gz" -C "$tools" terraform-docs

download nextest-rs/nextest/releases/download/cargo-nextest-0.9.155/cargo-nextest-0.9.155-x86_64-unknown-linux-gnu.tar.gz \
  57a03a92e0777006803c182d1008645f63970ee1a6ccba205f06ae9971d3ded3
tar -xzf "$tools/archive.tar.gz" -C "$tools" cargo-nextest

download liquibase/liquibase/releases/download/v4.33.0/liquibase-4.33.0.tar.gz \
  689acfcdc97bad0d4c150d1efab9c851e251b398cb3d6326f75e8aafe40ed578
tar -xzf "$tools/archive.tar.gz" -C "$tools/liquibase"
rm "$tools/archive.tar.gz"
