#!/usr/bin/env bash
set -euo pipefail
umask 077
if [[ ${1:-} != --offline ]]; then
  [[ $# == 4 ]]
  src=$1 work=$2 sha=$3 arch=$4
  [[ $sha =~ ^[0-9a-f]{40}$ && $arch =~ ^(aarch64|x86_64)$ ]]
  [[ $(uname -s) == Linux && $(uname -m) == "$arch" ]]
  [[ $(git -C "$src" rev-parse HEAD) == "$sha" && ! -e $work ]]
  mkdir -p "$work"/{home,tmp,cargo,rustup,dist}
  probe=$(command -v ip)
  entry=$(realpath "$0")
  rustup_cli=$(command -v rustup)
  py=$(command -v python3)
  if ! "$py" -c 'import tomllib' 2>/dev/null; then
    for candidate in "$RUNNER_TOOL_CACHE"/Python/3.1[1-4].*/*/bin/python3; do
      if [[ -x "$candidate" ]] && "$candidate" -c 'import tomllib'; then py=$candidate; break; fi
    done
    "$py" -c 'import tomllib'
  fi
  export RUSTUP_HOME="$work/rustup" CARGO_HOME="$work/cargo"
  "$rustup_cli" toolchain install 1.87.0 --profile minimal
  tools="$RUSTUP_HOME/toolchains/1.87.0-$arch-unknown-linux-gnu/bin"
  [[ $("$tools/rustc" --version) == 'rustc 1.87.0 '* ]]
  cd "$src"
  "$tools/cargo" fetch --locked
  printf 'public dependency acquisition complete; entering isolated build namespace\n'
  hostns=$(readlink /proc/self/ns/net)
  sudo unshare --net -- /bin/bash -eu -c '"$1" link set lo up; shift; exec "$@"' \
    _ "$probe" /usr/bin/setpriv --reuid="$(id -u)" --regid="$(id -g)" --clear-groups --no-new-privs \
    /usr/bin/env -i HOME="$work/home" TMPDIR="$work/tmp" PATH="$tools:/usr/bin:/bin" \
    CARGO_HOME="$work/cargo" CARGO_TARGET_DIR="$work/target" CARGO_NET_OFFLINE=true CARGO_TERM_COLOR=never \
    CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    GIT_ALLOW_PROTOCOL=file CSB_SOURCE_COMMIT="$sha" LC_ALL=C \
    /bin/bash "$entry" --offline "$src" "$work" "$sha" "$arch" "$hostns" "$py" "$probe"
  exit
fi
shift
[[ $# == 7 ]]
src=$1 work=$2 sha=$3 arch=$4 hostns=$5 py=$6 ip=$7
[[ $(readlink /proc/self/ns/net) != "$hostns" ]]
[[ $("$ip" -o link show | wc -l) -eq 1 && $("$ip" route | wc -l) -eq 0 ]]
"$py" - <<'PY'
import errno, socket
with socket.socket() as probe:
    probe.settimeout(1)
    try:
        probe.connect(('192.0.2.1', 443))
    except OSError as error:
        assert error.errno == errno.ENETUNREACH, error
    else:
        raise RuntimeError('external egress unexpectedly reachable')
PY
cd "$src"
[[ $(git rev-parse HEAD) == "$sha" ]]
cargo build --locked --offline --release --bin csb
binary="$CARGO_TARGET_DIR/release/csb"
binary_sha=$(sha256sum "$binary" | cut -d ' ' -f1)
[[ $("$binary" version) == 'csb 0.2.0-rc.6' ]]
cargo test --locked --offline --release --test csb_cli
[[ $(sha256sum "$binary" | cut -d ' ' -f1) == "$binary_sha" ]]
readelf -h "$binary" | grep -E 'Machine: *(AArch64|Advanced Micro Devices X86-64)'
case "$arch" in
  aarch64) readelf -h "$binary" | grep -q 'Machine: *AArch64' ;;
  x86_64) readelf -h "$binary" | grep -q 'Machine: *Advanced Micro Devices X86-64' ;;
  *) exit 2 ;;
esac
(
  cd "$work"
  git init -q fixture; cd fixture
  git config user.email qa@example.invalid; git config user.name QA
  printf "pub fn send(x: bool) { push(x); }\n" > queue.rs
  printf "pub fn quote(x: u32) {}\n" > catalog.rs
  git add queue.rs catalog.rs; git commit -qm base; base=$(git rev-parse HEAD)
  printf "pub fn send(x: bool) -> bool { if !x { return false; } push(x); true }\n" > queue.rs
  printf "pub fn quote(x: u64) {}\n" > catalog.rs
  git add queue.rs catalog.rs; git commit -qm head; head=$(git rev-parse HEAD)
  "$binary" review --repo "$work/fixture" --base "$base" --head "$head" --cache-dir "$work/cache" --out-dir "$work/result"
  "$binary" verify --dir "$work/result"
  for feature in "Coverage and provenance" "review-theme" Tide Signal Bloom Blueprint "Side by side" "Shared lanes" Walkthrough "class=.trace." "Pessimistic" "data-step="; do grep -q "$feature" "$work/result/index.html"; done
  "$binary" serve --dir "$work/result" --port 8521 >"$work/address" 2>"$work/serve.log" & pid=$!
  trap 'kill "$pid" 2>/dev/null || :' EXIT
  curl -fsS --retry 5 --retry-connrefused --retry-delay 1 --max-time 10 http://127.0.0.1:8521/ -o "$work/dist/report.html"
  cmp "$work/dist/report.html" "$work/result/index.html"
)
python_package="$work/source-package"
"$py" -I -B scripts/build_public_release.py --revision "$sha" --registry "$CARGO_HOME/registry/src" --output "$python_package" >/dev/null
name="csb-v0.2.0-rc.6-$arch-unknown-linux-gnu"
member="$work/package/$name"
mkdir -p "$member"
install -m 755 "$binary" "$member/csb"
archive="$python_package/codeshouldbehave-source-${sha:0:12}.tar.gz"
"$py" - "$archive" "$member" <<'PY'
import pathlib, shutil, sys, tarfile
archive, destination = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
with tarfile.open(archive, 'r:gz') as source:
    includes = {'LICENSE', 'THIRD_PARTY_NOTICES.md', 'sbom.cdx.json', 'docs/CLI_USAGE.md'}
    seen = set()
    for item in source:
        if item.name not in includes and not item.name.startswith('licenses/'):
            continue
        path = pathlib.PurePosixPath(item.name)
        assert item.isfile() and not path.is_absolute() and '..' not in path.parts and item.name not in seen
        seen.add(item.name)
        target = destination / path
        target.parent.mkdir(parents=True, exist_ok=True)
        with source.extractfile(item) as file, target.open('xb') as output:
            shutil.copyfileobj(file, output)
    assert includes <= seen and 'licenses/rust/inventory.json' in seen
PY
{
  printf 'release=%s\nsource_commit=%s\nsha256=%s\n' "$name" "$sha" "$binary_sha"
  printf 'native_machine=%s\nbuild_isolation=offline, loopback-only network namespace\n' "$(uname -m)"
  printf 'runner_platform='; . /etc/os-release; printf '%s\n' "$PRETTY_NAME"
  printf 'toolchain='; rustc --version
  file "$binary"; readelf -l "$binary" | grep 'interpreter'
  printf 'maximum_required_glibc='; objdump -T "$binary" | grep -oE 'GLIBC_[0-9.]+' | sort -V | tail -1
  sha256sum Cargo.lock
  printf 'cli_acceptance=18 tests: review, replay, verify, serve, tamper, nested containment\n'
} > "$member/PROVENANCE.txt"
cat "$member/PROVENANCE.txt"
(cd "$member"; find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS; sha256sum -c SHA256SUMS >/dev/null)
tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -C "$work/package" -cf - "$name" | gzip -n > "$work/dist/$name.tar.gz"
