#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
#export REGISTRY="registry:5000/"
cmd="docker buildx bake --push --builder bk --load $@"
echo ">>> $cmd"
$cmd
