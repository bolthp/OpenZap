#!/usr/bin/env bash
# Writes the files for the Flathub repository (github.com/flathub/<app id>)
# for a release tag that is already pushed:
#   scripts/flathub-manifest.sh v0.7.0 [OUT]      (default OUT: dist/flathub)
# The manifest is flatpak/<app id>.yml with the local source directory
# replaced by the tag on GitHub (Flathub builds from public sources only);
# cargo-sources.json is generated from Cargo.lock at that tag.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
app=io.github.bolthp.OpenZap
repo=https://github.com/bolthp/OpenZap.git
tag=${1:?usage: $0 vX.Y.Z [OUT]}
out=${2:-$root/dist/flathub}

# The commit the tag points to: the peeled entry (^{}) for annotated tags.
refs=$(git -C "$root" ls-remote "$repo" "refs/tags/$tag" "refs/tags/$tag^{}")
commit=$(printf '%s\n' "$refs" | awk '$2 ~ /\^\{\}$/ {print $1}')
[ -n "$commit" ] || commit=$(printf '%s\n' "$refs" | head -n1 | cut -f1)
[ -n "$commit" ] || { echo "tag $tag is not on $repo (push it first)" >&2; exit 1; }
local_commit=$(git -C "$root" rev-parse "$tag^{commit}")
[ "$commit" = "$local_commit" ] || { echo "tag $tag differs locally ($local_commit) and on GitHub ($commit)" >&2; exit 1; }

mkdir -p "$out"
# Replace the `type: dir` source block (path .. plus its skip list).
python3 -I - "$root/flatpak/$app.yml" "$out/$app.yml" "$repo" "$tag" "$commit" <<'PY'
import sys
src, dst, repo, tag, commit = sys.argv[1:]
lines = open(src).read().split("\n")
out, i = [], 0
while i < len(lines):
    line = lines[i]
    if line.strip() == "- type: dir":
        indent = line[: len(line) - len(line.lstrip())]
        out += [f"{indent}- type: git", f"{indent}  url: {repo}",
                f"{indent}  tag: {tag}", f"{indent}  commit: {commit}"]
        i += 1
        while i < len(lines) and lines[i].startswith(indent + "  "):
            i += 1
        continue
    out.append(line)
    i += 1
text = "\n".join(out)
assert "type: dir" not in text and f"commit: {commit}" in text
open(dst, "w").write(text)
PY

# cargo-sources.json from the tagged Cargo.lock.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
git -C "$root" archive "$tag" | tar -x -C "$tmp"
mkdir -p "$tmp/scripts"
cp "$root/scripts/flatpak-cargo-sources.sh" "$tmp/scripts/"
"$tmp/scripts/flatpak-cargo-sources.sh"
cp "$tmp/flatpak/cargo-sources.json" "$out/"
echo "Flathub files for $tag ($commit) in $out:"
ls -l "$out"
