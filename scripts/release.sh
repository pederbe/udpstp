#!/usr/bin/env bash
# Release job entry points. Pass identity between jobs through run outputs.
set -euo pipefail
export LC_ALL=C
tag=$GITHUB_REF_NAME
version=${tag#v}
package=target/package/udpstp-$version.crate
repo=repos/$GITHUB_REPOSITORY
[[ $GITHUB_REPOSITORY == pederbe/udpstp && $GITHUB_REF == "refs/tags/$tag" ]]
[[ $SOURCE_SHA =~ ^[0-9a-f]{40}$ && $SOURCE_SHA == "$GITHUB_SHA" && $SOURCE_SHA == "$(git rev-parse HEAD)" ]]
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[a-zA-Z0-9.-]+)?$ ]]

if [[ $tag == *-* ]]; then
    [[ $1 == preflight ]] # Previews only build archives.
    test "$(gh api "$repo/commits/refs/tags/$tag" --jq .sha)" = "$SOURCE_SHA"
    exit 0
fi

# A missing version permits an upload. Any other response must prove acceptance.
registry() {
    local code
    code=$(curl -sS --retry 2 --max-time 60 -A 'udpstp-release (https://github.com/pederbe/udpstp)' \
        -o "$RUNNER_TEMP/version.json" -w '%{http_code}' "https://crates.io/api/v1/crates/udpstp/$version")
    case $code in
        404) upload=true ;;
        200)
            [[ ${CRATE:-} =~ ^[0-9a-f]{64}$ ]] || { echo 'Resume the original Release run.' >&2; exit 1; }
            jq -e --arg v "$version" --arg digest "$CRATE" --arg sha "$SOURCE_SHA" '
              .version | .crate == "udpstp" and .num == $v and .yanked == false and .checksum == $digest and
              .trustpub_data.provider == "github" and .trustpub_data.repository == "pederbe/udpstp" and
              .trustpub_data.sha == $sha' "$RUNNER_TEMP/version.json" >/dev/null
            upload=false ;;
        *) echo "Registry HTTP $code" >&2; exit 1 ;;
    esac
}

digest() { sha256sum "$@" | cut -d' ' -f1; }
# Include drafts. Require one matching release and refuse unfinished uploads.
release() {
    current=$(gh api --paginate --slurp "$repo/releases?per_page=100" |
        jq -ce --arg tag "$tag" '[.[][] | select(.tag_name == $tag)] | select(length == 1) | .[0] |
          select(.id and .prerelease == false and .name == ("udpstp "+$tag) and
            all(.assets[]; .id and .state == "uploaded" and (.name | test("^[a-zA-Z0-9_.-]+$")) and
              (.digest | test("^sha256:[0-9a-f]{64}$"))))')
    id=$(jq -er .id <<< "$current")
    draft=$(jq -r .draft <<< "$current")
    identity=$(jq -cS '{id,tag_name,name,body}' <<< "$current" | digest)
    state=$(jq -cS '{id,tag_name,name,body,assets:([.assets[] | {id,name,digest}] | sort_by(.id))}' <<< "$current" | digest)
}
assets() {
    jq -r '.assets[] | (.digest | ltrimstr("sha256:")) + "  " + .name' <<< "$current" | sort
}

if [[ $1 != freeze ]]; then
    if [[ $1 != stage ]]; then registry; fi
    release
    # Ignore preview tags. Resolve the live ref last, including on Cargo's credential request.
    latest=$(git ls-remote --refs --tags origin | cut -f2 | grep -E '^refs/tags/v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1)
    test "$latest" = "$GITHUB_REF"
    test "$(gh api "$repo/commits/refs/tags/$tag" --jq .sha)" = "$SOURCE_SHA"
    if [[ $1 != publish ]]; then test "$draft" = true; fi
fi
case $1 in
    preflight)
        git merge-base --is-ancestor HEAD origin/main
        notes=$(awk -v v="[$version]" '/^## / { if (found) exit; found=($2==v && $3=="-"); next }
            found && (body || NF) { body=1; print }' CHANGELOG.md)
        test -n "$notes"
        jq -e --arg notes "$notes" '.body == $notes and .assets == []' <<< "$current" >/dev/null
        echo "draft=$identity" >> "$GITHUB_OUTPUT"
        ;;
    freeze)
        tar -xOzf "$package" "udpstp-$version/.cargo_vcs_info.json" |
            jq -e --arg sha "$SOURCE_SHA" '.git.sha1 == $sha and .git.dirty != true and .path_in_vcs == ""' >/dev/null
        echo "crate=$(digest "$package")" >> "$GITHUB_OUTPUT"
        cd dist
        # The qualification matrix checks each archive and installed package.
        win=udpstp-$tag-x86_64-pc-windows-msvc
        unzip -p "$win.zip" "$win/udpstp.exe" | cmp udpstp.exe -
        for file in udpstp-bin.{PKGBUILD,SRCINFO} udpstp-x86_64.pkg.tar.zst udpstp-"$tag".cdx.json; do test -s "$file"; done
        sha256sum udpstp-* udpstp_* udpstp.exe > SHA256SUMS
        sh ../contrib/homebrew/render-formula.sh "$version" SHA256SUMS > udpstp.rb
        sha256sum udpstp.rb >> SHA256SUMS
        test "$(wc -l < SHA256SUMS)" = 17
        test "$(find . -mindepth 1 | wc -l)" = 18
        echo "sums=$(digest SHA256SUMS)" >> "$GITHUB_OUTPUT"
        ;;
    stage)
        test "$identity" = "${DRAFT:?}"
        test "$(digest "$package")" = "${CRATE:?}"
        cd dist
        test "$(digest SHA256SUMS)" = "${SUMS:?}"
        sha256sum -- * | sort > "$RUNNER_TEMP/expected"
        { cat SHA256SUMS; sha256sum SHA256SUMS; } | sort | diff -u "$RUNNER_TEMP/expected" -
        assets > "$RUNNER_TEMP/existing"
        comm -23 "$RUNNER_TEMP/existing" "$RUNNER_TEMP/expected" | diff /dev/null -
        jq -r '.assets[].id' <<< "$current" > "$RUNNER_TEMP/ids"
        for file in *; do
            if ! jq -e --arg file "$file" 'any(.assets[]; .name == $file)' <<< "$current" >/dev/null; then
                gh api --method POST "https://uploads.github.com/$repo/releases/$id/assets?name=$file" \
                    -H 'Content-Type: application/octet-stream' --input "$file" --jq .id >> "$RUNNER_TEMP/ids"
            fi
        done
        release
        [[ $draft == true && $identity == "$DRAFT" ]]
        jq -r '.assets[].id' <<< "$current" | sort | diff -u <(sort "$RUNNER_TEMP/ids") -
        assets | diff -u "$RUNNER_TEMP/expected" -
        echo "state=$state" >> "$GITHUB_OUTPUT"
        ;;
    check)
        test "$state" = "${QUALIFIED_DRAFT:?}"
        echo "upload=$upload" >> "$GITHUB_OUTPUT"
        ;;
    verify)
        [[ $state == "${QUALIFIED_DRAFT:?}" && $upload == true ]]
        ;;
    publish)
        [[ $state == "${QUALIFIED_DRAFT:?}" && $upload == false ]]
        if [[ $draft == true ]]; then
            gh api --method PATCH "$repo/releases/$id" -F draft=false --silent
            release
            test "$state" = "$QUALIFIED_DRAFT"
            echo published=true >> "$GITHUB_OUTPUT"
        fi
        jq -e '.draft == false and .immutable == true' <<< "$current" >/dev/null
        ;;
    *) exit 2 ;;
esac
