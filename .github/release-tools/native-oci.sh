#!/usr/bin/env bash
set -euo pipefail
umask 077
pod() {
  local store=$1; shift
  podman --root "$work/$store" --runroot "$work/$store-run" --storage-driver vfs --events-backend file "$@"
}
if [[ ${1:-} != --offline ]]; then
  [[ $# == 6 ]]
  work=$1 pin=$2 arch=$3 machine=$4 rust=$5 alpine=$6
  entry=$(realpath "$0")
  [[ $(uname -s) == Linux && $(uname -m) == "$machine" && ! -e $work ]]
  [[ $pin =~ ^[a-f0-9]{40}$ && $rust =~ ^sha256:[a-f0-9]{64}$ && $alpine =~ ^sha256:[a-f0-9]{64}$ ]]
  mkdir -p "$work"/{context,dist,public,home,cargo}
  git archive "$pin" -- Cargo.toml Cargo.lock src fixtures/demo migrations examples | tar xf - -C "$work/context"
  cp LICENSE THIRD_PARTY_NOTICES.md "$work/dist/"
  for kind in builder runtime; do
    case "$kind" in
      builder) upstream="docker.io/library/rust@$rust"; alpine_branch=3.21; packages=(build-base git) ;;
      runtime) upstream="docker.io/library/alpine@$alpine"; alpine_branch=3.25; packages=(git ca-certificates) ;;
    esac
    local_ref="localhost/csb-base:$kind"
    mkdir -p "$work/context/apk-$kind"
    chmod 0777 "$work/context/apk-$kind"
    printf '%s\n' '{}' > "$work/public/registry-auth.json"
    sudo -n /usr/bin/env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME="$work/home" \
      podman --root "$work/acquire" --runroot "$work/acquire-run" --storage-driver vfs --events-backend file \
      pull --authfile "$work/public/registry-auth.json" "$upstream"
    run_acquire() { sudo -n /usr/bin/env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME="$work/home" \
      podman --root "$work/acquire" --runroot "$work/acquire-run" --storage-driver vfs --events-backend file "$@"; }
    [[ $(run_acquire image inspect --format '{{.Architecture}}/{{.Os}}' "$upstream") == "$arch/linux" ]]
    run_acquire tag "$upstream" "$local_ref"
    run_acquire run --rm --pull=never --cap-drop=all --security-opt=no-new-privileges \
      --volume "$work/context/apk-$kind:/inputs:rw" --entrypoint /bin/sh "$local_ref" \
      -ec 'printf "https://dl-cdn.alpinelinux.org/alpine/v%s/main\n" "$1" >/tmp/csb-repositories; shift; apk --repositories-file /tmp/csb-repositories update; apk --repositories-file /tmp/csb-repositories fetch --recursive --output /inputs "$@"; apk verify /inputs/*.apk' \
      _ "$alpine_branch" "${packages[@]}"
    run_acquire save --format docker-archive --output "$work/public/$kind.tar" "$local_ref"
  done
  export CARGO_HOME="$work/cargo"
  (cd "$work/context"; cargo vendor --locked --versioned-dirs vendor > "$work/public/vendor-config.txt")
  (cd "$work/context"; find apk-builder apk-runtime -type f -print0 | sort -z | xargs -0 sha256sum) > "$work/dist/APK-SHA256SUMS"
  source_epoch=$(git show -s --format=%ct "$pin")
  hostnet=$(readlink /proc/self/ns/net)
  sudo -n unshare --net -- /bin/bash -eu -c 'ip link set lo up; exec /usr/bin/env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME="$1/home" /bin/bash "$2" --offline "$@"' \
     _ "$work" "$entry" "$pin" "$arch" "$rust" "$alpine" "$hostnet" "$source_epoch"
  sudo -n chown -R "$(id -u):$(id -g)" "$work/dist"
  exit
fi
shift
[[ $# == 8 ]]
work=$1; pin=$3; arch=$4; rust=$5; alpine=$6; hostnet=$7; source_epoch=$8
[[ $(readlink /proc/self/ns/net) != "$hostnet" && $(ip -o link show | wc -l) == 1 && -z $(ip route) ]]
(cd "$work/context"; sha256sum -c "$work/dist/APK-SHA256SUMS" >/dev/null)
for kind in builder runtime; do
  pod isolated load --input "$work/public/$kind.tar" >/dev/null
  pod isolated image exists "localhost/csb-base:$kind"
done
cat > "$work/context/Containerfile" <<'RECIPE'
FROM localhost/csb-base:builder AS builder
COPY apk-builder/ /inputs/
RUN apk add --no-network --repositories-file /dev/null /inputs/*.apk
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY fixtures/demo/ fixtures/demo/
COPY migrations/ migrations/
COPY examples/ examples/
COPY vendor/ vendor/
RUN mkdir -p .cargo && printf '[source.crates-io]\nreplace-with="vendored"\n[source.vendored]\ndirectory="vendor"\n' > .cargo/config.toml \
 && rustc --version | grep '^rustc 1\.87\.0 ' \
 && cargo build --offline --locked --release --bin csb
FROM localhost/csb-base:runtime
COPY apk-runtime/ /inputs/
RUN apk add --no-network --repositories-file /dev/null /inputs/*.apk && rm -rf /inputs
COPY --from=builder /build/target/release/csb /usr/local/bin/csb
WORKDIR /repo
ENTRYPOINT ["csb"]
CMD ["help"]
RECIPE
ref=localhost/csb:v0.2.0-rc.6
pod isolated build --pull=false --network=none --squash --timestamp "$source_epoch" \
  --label "org.opencontainers.image.revision=$pin" --label org.opencontainers.image.source=https://github.com/SSC-SDE/CodeShouldBehave \
  --tag "$ref" --file "$work/context/Containerfile" "$work/context"
[[ $(pod isolated image inspect --format '{{.Architecture}}/{{.Os}}' "$ref") == "$arch/linux" ]]
runtime=(--rm --pull=never --network=none --user=65534:65534 --read-only --cap-drop=all --security-opt=no-new-privileges --pids-limit=96 --memory=768m --cpus=2)
mkdir -p "$work/output"
chown 65534:65534 "$work/output"
pod isolated run "${runtime[@]}" --volume "$work/output:/reports:rw" --tmpfs /work:rw,nosuid,nodev,noexec,size=128m,mode=1777 --env HOME=/work --entrypoint /bin/sh "$ref" -ec '
  test "$(csb version)" = "csb 0.2.0-rc.6"
  cd /work; git init -q fixture; cd fixture
  git config user.email qa@example.invalid; git config user.name QA
  printf "pub fn send(x: bool) { push(x); }\n" > queue.rs
  printf "pub fn quote(x: u32) {}\n" > catalog.rs
  git add queue.rs catalog.rs; git commit -qm base; base=$(git rev-parse HEAD)
  printf "pub fn send(x: bool) -> bool { if !x { return false; } push(x); true }\n" > queue.rs
  printf "pub fn quote(x: u64) {}\n" > catalog.rs
  git add queue.rs catalog.rs; git commit -qm head; head=$(git rev-parse HEAD)
  csb review --repo /work/fixture --base "$base" --head "$head" --cache-dir /work/cache --out-dir /work/result
  csb verify --dir /work/result
  for feature in "Coverage and provenance" "review-theme" Tide Signal Bloom Blueprint "Side by side" "Shared lanes" Walkthrough "class=.trace." "Pessimistic" "data-step="; do grep -q "$feature" /work/result/index.html; done
  csb serve --dir /work/result --port 8521 >/work/address 2>/work/serve.log & pid=$!
  trap "kill $pid 2>/dev/null || :" EXIT
  for i in 1 2 3 4 5; do if test -s /work/address; then break; fi; sleep 1; done
  grep -q "http://127.0.0.1:8521" /work/address
  wget -q -O /work/index http://127.0.0.1:8521/
  cmp /work/index /work/result/index.html
  cp /work/index /reports/report.html
  if wget -q -O /dev/null http://127.0.0.1:8521/.git/config; then exit 4; fi
  if wget -q -O /dev/null http://127.0.0.1:8521/%2e%2e/fixture/lib.rs; then exit 5; fi
  printf tamper >> /work/result/canonical.json
  if csb verify --dir /work/result; then exit 6; fi
  echo native_container_review_verify_serve_and_tamper_passed
'
install -m 644 "$work/output/report.html" "$work/dist/report.html"
pod isolated run "${runtime[@]}" --entrypoint /bin/cat "$ref" /lib/apk/db/installed > "$work/dist/apk-installed.txt"
python3 - "$work/dist/apk-installed.txt" "$work/dist/runtime-sbom.cdx.json" "$pin" <<'PY'
import json, pathlib, sys
source, output, commit=sys.argv[1:]
packages=[]
for record in pathlib.Path(source).read_text().strip().split('\n\n'):
    values=dict(line.split(':',1) for line in record.splitlines() if ':' in line)
    if 'P' in values and 'V' in values:
        packages.append({'type':'library','name':values['P'],'version':values['V'],'purl':f"pkg:apk/alpine/{values['P']}@{values['V']}"})
assert any(p['name']=='git' for p in packages)
pathlib.Path(output).write_text(json.dumps({'bomFormat':'CycloneDX','specVersion':'1.6','version':1,'metadata':{'component':{'type':'container','name':'csb','version':'0.2.0-rc.6'},'properties':[{'name':'csb:source_commit','value':commit},{'name':'csb:scope','value':'Alpine installed OS package inventory; Rust source locks supplied separately'}]},'components':packages},sort_keys=True)+'\n')
PY
cp "$work/context/Cargo.lock" "$work/dist/"
pod isolated save --format oci-archive --output "$work/dist/platform.oci.tar" "$ref"
skopeo inspect --raw "oci-archive:$work/dist/platform.oci.tar" > "$work/dist/manifest.json"
printf 'source=%s\narchitecture=%s\nrust_base=%s\nalpine_base=%s\nplatform_manifest=sha256:%s\n' \
  "$pin" "$arch" "$rust" "$alpine" "$(sha256sum "$work/dist/manifest.json" | cut -d ' ' -f1)" | tee "$work/dist/PROVENANCE.txt"
(cd "$work/dist"; tar --format=ustar --mtime=@0 --owner=0 --group=0 --sort=name -cf - APK-SHA256SUMS Cargo.lock LICENSE THIRD_PARTY_NOTICES.md PROVENANCE.txt manifest.json runtime-sbom.cdx.json platform.oci.tar | gzip -n > "csb-oci-$arch.tar.gz")
