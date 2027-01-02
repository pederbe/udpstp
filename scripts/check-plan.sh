#!/usr/bin/env bash
# Compare committed revisions only, including both sides of renames.
set -euo pipefail
repo=$1 base=$2 commit=$3
paths=$(mktemp)
trap 'rm -f "$paths"' EXIT
full=false
website=false
if [[ -z $base ]] || ! git -C "$repo" cat-file -e "$base^{commit}" 2>/dev/null; then
    full=true
    website=true
else
    git -C "$repo" diff --no-renames --name-only -z "$base" "$commit" -- > "$paths"
    if [[ ! -s $paths ]]; then full=true; fi
    while IFS= read -r -d '' path; do
        case "$path" in
          # These workflows monitor published releases. Keep release builds,
          # shared actions and unknown workflows on the full path.
          .github/workflows/distribution.yml|.github/workflows/distribution-alerts.yml) ;;
          renovate.json|.github/ISSUE_TEMPLATE/*|.github/PULL_REQUEST_TEMPLATE.md) ;;
          src/*|crates/*|scripts/*|xtask/*|fuzz/*|tools/*|tests/*|fixtures/*|examples/*|contrib/*|.github/*|docs/adr/*|docs/conformance/*|docs/rfc/*|docs/guides/windows.md) full=true ;;
          *.md|docs/*|website/*) ;;
          *) full=true ;;
        esac
        case "$path" in
          .github/actions/*|scripts/check-plan.sh|scripts/check-commands.sh|website/*|docs/*|GLOSSARY.md|README.md|CONTRIBUTING.md|CHANGELOG.md|SECURITY.md|Cargo*|rust-toolchain.toml|src/*|tests/*|xtask/*|scripts/build-site.sh|install/*|.github/workflows/ci.yml|.github/workflows/website.yml) website=true ;;
        esac
    done < "$paths"
fi
printf 'full=%s\nwebsite=%s\n' "$full" "$website"
