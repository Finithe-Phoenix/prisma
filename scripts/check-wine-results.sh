#!/usr/bin/env bash
# Verify a local kit's evidence without inferring the host from guest output.
set -euo pipefail
if (( $# != 2 )); then echo "usage: $0 kit-directory results-directory" >&2; exit 64; fi
kit=$(realpath "$1")
cd "$2"
cmp "$kit/inputs.sha256" inputs.sha256
cmp "$kit/prisma-wine-build.json" prisma-wine-build.json
for f in kit.exit result.exit; do printf '0\n' | cmp - "$f"; done
provider=$(awk '$2=="xtajit64.dll" {print $1}' inputs.sha256)
[[ $provider =~ ^[a-f0-9]{64}$ ]]
prior=0
for i in 1 2 3; do
  for op in init launch stop wait; do printf '0\n' | cmp - "$i.$op.exit"; done
  printf '30.6.3\n' | cmp - "$i.stdout"
  printf '%s\n' "$provider" | cmp - "$i.provider"
  for stage in before after; do
    printf 'processes=0 fds=0 maps=0\n' | cmp - "$i.$stage"
  done
  grep -aiEq 'trace:loaddll:.*loaded.*[\\/]xtajit64\.dll".*: native[[:space:]]*$' "$i.stderr"
  rc=0
  grep -aiEq 'prisma-(error:|trace:|progress|failure)|fatal error:|panic:|:err:' "$i.stderr" || rc=$?
  [[ $rc == 1 ]]
  start=$(cat "$i.start")
  end=$(cat "$i.end")
  [[ $start =~ ^[0-9]+[.][0-9]+$ && $end =~ ^[0-9]+[.][0-9]+$ ]]
  LC_ALL=C awk -v i="$i" -v begin="$start" -v end="$end" -v prior="$prior" 'BEGIN {
    if (begin < prior || end < begin) exit 1
    printf "cycle=%d seconds=%.2f\n", i, end-begin
  }'
  prior=$end
done
echo 'Verified three cycles against local kit inputs. Host identity requires separate evidence.'
