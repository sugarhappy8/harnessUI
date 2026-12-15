#!/usr/bin/env bash
# Every outbound HTTP client in production code must go through crates/net
# (ARCHITECTURE.md 13.6). Fails if any other Rust file builds a reqwest client
# directly, lets rmcp build a default client, or uses NetClient::library_parts
# outside crates/mcp-host.
set -euo pipefail

if [ $# -ge 1 ]; then
  root="$1"
else
  root="$(cd "$(dirname "$0")/.." && pwd)"
fi

cd "$root"

search_dirs=()
[ -d crates ] && search_dirs+=(crates)
[ -d src-tauri/src ] && search_dirs+=(src-tauri/src)

if [ ${#search_dirs[@]} -eq 0 ]; then
  echo "network check passed"
  exit 0
fi

hits=""

while IFS= read -r file; do
  rel="${file#./}"
  case "$rel" in
    crates/net/*|*/tests/*|*/tests.rs|*_tests.rs)
      continue
      ;;
  esac

  direct=$(grep -nE 'reqwest::Client::(builder|new|default)|reqwest::get\(|ClientBuilder::(new|default)\(|reqwest::blocking::|StreamableHttpClientTransport::from_uri' "$rel" \
    | grep -vE '^[0-9]+:[[:space:]]*//' \
    | grep -v '// net-ok:' || true)
  if [ -n "$direct" ]; then
    while IFS= read -r line; do
      lineno="${line%%:*}"
      hits+="${rel}:${lineno}"$'\n'
    done <<< "$direct"
  fi

  if grep -q 'reqwest' "$rel"; then
    bare=$(grep -nE '(^|[^A-Za-z0-9_])Client::(builder|new|default)\(' "$rel" \
      | grep -vE 'reqwest::Client::(builder|new|default)' \
      | grep -vE '^[0-9]+:[[:space:]]*//' \
      | grep -v '// net-ok:' || true)
    if [ -n "$bare" ]; then
      while IFS= read -r line; do
        lineno="${line%%:*}"
        hits+="${rel}:${lineno}"$'\n'
      done <<< "$bare"
    fi
  fi

  case "$rel" in
    crates/mcp-host/*)
      ;;
    *)
      parts=$(grep -nE 'library_parts\(' "$rel" \
        | grep -vE '^[0-9]+:[[:space:]]*//' \
        | grep -v '// net-ok:' || true)
      if [ -n "$parts" ]; then
        while IFS= read -r line; do
          lineno="${line%%:*}"
          hits+="${rel}:${lineno}"$'\n'
        done <<< "$parts"
      fi
      ;;
  esac
done < <(find "${search_dirs[@]}" -type f -name '*.rs' | LC_ALL=C sort)

if [ -n "$hits" ]; then
  printf "HTTP client built outside crates/net:\n%s" "$hits"
  exit 1
fi

echo "network check passed"
