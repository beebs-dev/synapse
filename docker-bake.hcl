variable "REGISTRY" {
  default = ""
}

group "default" {
  targets = [
    "clibox",
    "vault",
    "fs",
    "iam",
    "scribe"
  ]
}

target "base" {
  context    = "./"
  dockerfile = "base/Dockerfile"
  tags       = ["${REGISTRY}thavlik/synapse-base:latest"]
  push       = false
}

target "scribe" {
  contexts   = { base_context = "target:base" }
  context    = "./"
  dockerfile = "scribe/Dockerfile"
  args       = { BASE_IMAGE = "base_context" }
  tags       = ["${REGISTRY}thavlik/synapse-scribe:latest"]
  push       = true
}

target "clibox" {
  contexts   = { base_context = "target:base" }
  context    = "./"
  dockerfile = "cli/Dockerfile"
  args       = { BASE_IMAGE = "base_context" }
  tags       = ["${REGISTRY}thavlik/synapse-clibox:latest"]
  push       = true
}

target "iam" {
  contexts   = { base_context = "target:base" }
  context    = "./"
  dockerfile = "iam/Dockerfile"
  args       = { BASE_IMAGE = "base_context" }
  tags       = ["${REGISTRY}thavlik/synapse-iam:latest"]
  push       = true
}

target "fs" {
  contexts   = { base_context = "target:base" }
  context    = "./"
  dockerfile = "fs/Dockerfile"
  args       = { BASE_IMAGE = "base_context" }
  tags       = ["${REGISTRY}thavlik/synapse-fs:latest"]
  push       = true
}

target "vault" {
  contexts   = { base_context = "target:base" }
  context    = "./"
  dockerfile = "vault/Dockerfile"
  args       = { BASE_IMAGE = "base_context" }
  tags       = ["${REGISTRY}thavlik/synapse-vault:latest"]
  push       = true
}
