#!/bin/sh
# Prints build=true|false and tag=<version to publish, or empty> for release.yml.
set -eu
version=$(sed -n 's/^pub const VERSION: &str = "\(.*\)";.*/\1/p' appinfo/src/lib.rs)
[ -n "$version" ] || { echo "no VERSION in appinfo/src/lib.rs" >&2; exit 1; }

say() { echo "$3" >&2; echo "build=$1"; echo "tag=$2"; exit 0; }

[ "$GITHUB_EVENT_NAME" = workflow_dispatch ] && say true "" "Trial build, nothing is published."
if [ "$GITHUB_REF_TYPE" = tag ]; then
    [ "$GITHUB_REF_NAME" = "$version" ] || { echo "tag $GITHUB_REF_NAME, but VERSION is $version" >&2; exit 1; }
    say true "$version" "Publishing $version from its tag."
fi
if gh release view "$version" --repo "$GITHUB_REPOSITORY" >/dev/null 2>&1; then
    say false "" "$version is already published. Bump VERSION to release again."
fi
# GitHub can take a moment to link a merge to its pull request.
for wait in 0 5 15; do
    sleep "$wait"
    merged=$(gh api "repos/$GITHUB_REPOSITORY/commits/$GITHUB_SHA/pulls" \
        --jq "[.[] | select(.merged_at != null and .merge_commit_sha == \"$GITHUB_SHA\")] | length")
    [ "$merged" -gt 0 ] && say true "$version" "Publishing $version from a merged pull request."
done
say false "" "Not a merged pull request, so $version is not published."
