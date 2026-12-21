#!/usr/bin/env bash
set -euo pipefail
umask 077
# Use an already installed local image. Never publish or pull a runtime.
if (($# != 2)); then echo "usage: $0 kit-directory new-output-directory" >&2; exit 64; fi
kit=$(realpath "$1")
out=$2
mkdir "$out"
(cd "$kit" && sha256sum --quiet --strict -c kit.sha256)
d=(docker.exe --host npipe:////./pipe/dockerDesktopLinuxEngine)
name=prisma-verify-$(cut -c1-12 /proc/sys/kernel/random/uuid)
image=debian:trixie-slim@sha256:3a39a0592364683e6bab97937b72cad5a8fa6dcbbee90edb3bb48c7f8e94f258
id=$("${d[@]}" run --pull never --platform linux/arm64 --network none \
    --memory 768m --memory-swap 768m --cpus 2 --rm --name "$name" \
    -e QEMU_CPU=max,sve=off -e GLIBC_TUNABLES=glibc.cpu.hwcaps=-SVE \
    -d "$image" sleep 5100 |tr -d '\r')
[[ $id =~ ^[0-9a-f]{64}$ ]]
cleanup() {
  local rc=$?
  trap - EXIT
  "${d[@]}" exec "$id" cat /sys/fs/cgroup/memory.events >"$out/memory.events" || rc=1
  "${d[@]}" rm -f "$id" || rc=1
  if ((rc == 0)); then
    grep -qx 'oom 0' "$out/memory.events" || rc=1
    grep -qx 'oom_kill 0' "$out/memory.events" || rc=1
  fi
  exit "$rc"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
printf '%s\n' "$id" >"$out/container.id"
gzip -dc "$kit/kit.tar.gz" | timeout -k 10s 480s "${d[@]}" exec -i "$id" bash -ec 'mkdir /kit; tar -C /kit -xf -'
echo "archive extracted"
status=0
timeout -k 15s 4050s "${d[@]}" exec "$id" bash /kit/run.sh >"$out/driver.log" 2>&1 || status=$?
cat "$out/driver.log"
printf '%s\n' "$status" >"$out/driver.exit"
result=$(sed -n 's/^evidence=//p' "$out/driver.log"|tr -d '\r')
[[ $result =~ ^/kit/results\.[A-Za-z0-9]{8}$ ]]
"${d[@]}" cp "$id:$result" - | tar -C "$out" -xf -
if ((status)); then exit "$status"; fi
bash "$(dirname "$0")/check-wine-results.sh" "$kit" "$out/${result##*/}"
