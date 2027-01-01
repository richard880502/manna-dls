#!/usr/bin/env bash
# Publishes an image a pull request already built and tested under this commit's name:
#
#     reuse_image.sh <image>@sha256:… <image>:<commit> <commit>
#
# Only BUILD_COMMIT (reported by /api/health) changes, which is metadata: no layer is added or
# rebuilt. Fails unless the result is otherwise the same image; the caller then builds from source.
set -euo pipefail
source_image=$1 target=$2 commit=$3
[[ $source_image =~ @sha256:[0-9a-f]{64}$ && $commit =~ ^[0-9a-f]{40}$ ]]

docker buildx build --quiet --push --tag "$target" - <<DOCKERFILE
FROM $source_image
ENV BUILD_COMMIT=$commit
DOCKERFILE

# The platform's image config. `.Image` is the config itself, or one per platform.
config() {
  docker buildx imagetools inspect "$1" --format '{{json .Image}}' |
    jq -S 'if has("rootfs") then . else .["linux/amd64"] end'
}
without_commit='{os, architecture, rootfs, config: (.config | .Env |= map(select(startswith("BUILD_COMMIT=") | not)))}'
before=$(config "$source_image")
after=$(config "$target")
jq -e '.rootfs.diff_ids | length > 0' <<<"$after" >/dev/null
diff <(jq -S "$without_commit" <<<"$before") <(jq -S "$without_commit" <<<"$after")
jq -e --arg want "BUILD_COMMIT=$commit" '[.config.Env[] | select(startswith("BUILD_COMMIT="))] == [$want]' <<<"$after" >/dev/null
echo "$target is $source_image with BUILD_COMMIT=$commit"
