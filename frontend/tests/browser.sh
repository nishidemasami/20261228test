#!/usr/bin/env bash
# Requires npm ci, Python playwright and Chromium (CHROMIUM or PATH).
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -R src package.json tsconfig.json next.config.ts "$tmp/"
ln -s "$PWD/node_modules" "$tmp/node_modules"
cat > "$tmp/src/app/auth.ts" <<'MOCK'
import type { CognitoUserSession } from "amazon-cognito-identity-js";

export async function authenticate(...args: string[]) {
  sessionStorage.setItem("mock", args[1]);
  return {
    isValid: () => !sessionStorage.getItem("expired"),
    getAccessToken: () => ({ getJwtToken: () => args[1] }),
  } as CognitoUserSession;
}
MOCK
(cd "$tmp" && NEXT_TELEMETRY_DISABLED=1 npm run build)
python3 tests/browser.py "$tmp/out"
