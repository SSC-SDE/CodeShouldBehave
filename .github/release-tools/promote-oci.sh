#!/usr/bin/env bash
set -euo pipefail
umask 077
work=$1
repo=SSC-SDE/CodeShouldBehave
tag=v0.2.0-rc.6
image=ghcr.io/ssc-sde/csb
pin=5a824b9ebbec8ec5c6f4b05af8c4613f6fa0bd43
builder=fbec26afef9e93dbab4c2098247b2444b4d39c51
stable=sha256:df3f592939a97bc0a4f751bc55333097b543f623f16426993d076ec3f4b282fb
[[ ${GITHUB_REPOSITORY:?} == "$repo" && ${GITHUB_REF:?} == refs/heads/qa/rc6-oci-publish-202701 && ! -e $work ]]
mkdir -p "$work/home"
cd "$work"
curl -q -fsSL --proto '=https' --max-time 20 \
  https://github.com/oras-project/oras/releases/download/v1.3.0/oras_1.3.0_linux_amd64.tar.gz -o oras.tgz
printf '%s  %s\n' 6cdc692f929100feb08aa8de584d02f7bcc30ec7d88bc2adc2054d782db57c64 oras.tgz | sha256sum -c -
tar -xOzf oras.tgz oras > oras
chmod 0700 oras
release=$(gh api --method GET "repos/$repo/releases/tags/$tag")
[[ $(jq -er 'select(.prerelease and (.draft|not) and .id==506786086)|.tag_name' <<< "$release") == "$tag" ]]
[[ $(gh api --method GET "repos/$repo/git/ref/tags/$tag" --jq .object.sha) == "$pin" ]]
declare -A manifest=( [amd64]=sha256:96f01a840a7acc8240d18fb01ea156b99788f0bfd82873dcdacd2b1c8f7e836b [arm64]=sha256:7d351e90a50fcd0013b773568ca4ca5c4cc96101ac2cc761e66d3ab40dd4f888 )
declare -A archive_pin=( [amd64]=8a7e9e82dbc197ff506336d7ecbe95dbede3df4eae7c263e86120773669e84cb [arm64]=41785a7503a570bb3673a04ea9846506b154279d1d6d1b76038ad20bc5543e6a )
for a in amd64 arm64; do
  f="csb-oci-$a.tar.gz"
  curl -q -fsSL --proto '=https' --max-time 30 "https://github.com/$repo/releases/download/$tag/$f" -o "$f"
  printf '%s  %s\n' "${archive_pin[$a]}" "$f" | sha256sum -c -
  gh attestation verify "$f" --repo "$repo" --source-ref refs/heads/qa/rc6-native-202701 --source-digest "$builder" --signer-workflow "$repo/.github/workflows/rc6-oci.yml" --deny-self-hosted-runners >/dev/null
  tar -xOzf "$f" platform.oci.tar > "$a.oci.tar"
  skopeo inspect --raw "oci-archive:$work/$a.oci.tar" > "$a.manifest.json"
  [[ sha256:$(sha256sum "$a.manifest.json" | cut -d ' ' -f1) == "${manifest[$a]}" ]]
  skopeo inspect --config "oci-archive:$work/$a.oci.tar" | jq -e --arg a "$a" --arg source "$pin" 'select(.architecture==$a and .os=="linux" and .config.Labels["org.opencontainers.image.revision"]==$source)' >/dev/null
done
public_token=$(curl -q -fsS --proto '=https' --max-time 10 'https://ghcr.io/token?service=ghcr.io&scope=repository:ssc-sde/csb:pull' | jq -er .token)
fetch() {
  printf 'header = "Authorization: Bearer %s"\n' "$public_token" | curl -q -sS --proto '=https' --max-time 12 --config - \
    -H 'Accept: application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json' \
    -o "$2" -w '%{http_code}' "https://ghcr.io/v2/ssc-sde/csb/manifests/$1"
}
[[ $(fetch latest stable-before.json) == 200 && sha256:$(sha256sum stable-before.json | cut -d ' ' -f1) == "$stable" ]]
[[ $(fetch "$tag" tag-before.json) == 404 ]]
printf '%s' "${GH_TOKEN:?}" | ./oras login --registry-config "$work/auth.json" --username "$GITHUB_ACTOR" --password-stdin ghcr.io
unset GH_TOKEN
trap 'rm -f -- "$work/auth.json"' EXIT
for a in amd64 arm64; do
  ./oras cp --to-registry-config "$work/auth.json" --from-oci-layout \
    "$work/$a.oci.tar@${manifest[$a]}" "$image@${manifest[$a]}"
done
jq -cn --arg amd64 "${manifest[amd64]}" --arg arm64 "${manifest[arm64]}" \
  --argjson amd_size "$(stat -c %s amd64.manifest.json)" --argjson arm_size "$(stat -c %s arm64.manifest.json)" '
  def platform($arch; $digest; $size):
    {mediaType:"application/vnd.oci.image.manifest.v1+json",digest:$digest,size:$size,platform:{os:"linux",architecture:$arch}};
  {schemaVersion:2,mediaType:"application/vnd.oci.image.index.v1+json",
   manifests:[platform("amd64";$amd64;$amd_size),platform("arm64";$arm64;$arm_size)]}' > proposed-index.json
index=sha256:$(sha256sum proposed-index.json | cut -d ' ' -f1)
[[ $(fetch "$tag" tag-before-index.json) == 404 ]]
./oras manifest push --registry-config "$work/auth.json" --media-type application/vnd.oci.image.index.v1+json "$image:$tag" proposed-index.json
[[ $(fetch "$tag" index.json) == 200 ]]; cmp proposed-index.json index.json
jq -e --arg amd64 "${manifest[amd64]}" --arg arm64 "${manifest[arm64]}" '
  (.manifests|length)==2 and ([.manifests[]|select(.platform.os=="linux")|[.platform.architecture,.digest]]|sort)==[["amd64",$amd64],["arm64",$arm64]]' index.json >/dev/null
[[ $(fetch "$index" index-by-digest.json) == 200 ]]; cmp index.json index-by-digest.json
HOME="$work/home" ./oras cp --to-oci-layout "$image@$index" "$work/registry-readback:verified"
for a in amd64 arm64; do f="$work/registry-readback/blobs/sha256/${manifest[$a]#sha256:}"; cmp "$f" "$a.manifest.json"; done
[[ $(fetch latest stable-after.json) == 200 ]]; cmp stable-before.json stable-after.json
printf 'digest=%s\n' "$index" >> "$GITHUB_OUTPUT"
printf '\nCSB_GHCR_INDEX %s@%s\nCSB_GHCR_AMD64 %s\nCSB_GHCR_ARM64 %s\nCSB_GHCR_LATEST_UNCHANGED %s\n' \
  "$image" "$index" "${manifest[amd64]}" "${manifest[arm64]}" "$stable"
