# dyn-rt root tasks (nushell). Run from the repo root via the wrapper:
#   ./taskw check                                full global sweep
#   ./taskw rs test                              rust workspace-wide task
#   ./taskw ts build                             ts workspace-wide task
#   ./taskw libs/rust/uri test                   per-module task: any directory that
#   ./taskw libs/typescript/runtime/fn-kernel check   has its own tasks.nu
# Directly: nu tasks.nu <same args>; a module's tasks.nu also runs standalone
# (nu libs/rust/uri/tasks.nu test) when invoked from the repo root.
#
# cargo runs with --offline by repo convention (warm caches; network is only
# for pnpm installs and the one-time nushell download by ./taskw).

def print-usage [] {
  print "dyn-rt tasks (run from repo root: `./taskw <task>`):"
  print "  check                                  full sweep (rs + ts, test/lint/build/fmt-check)"
  print "  rs test | rs lint | rs build | rs fmt | rs fmt-check"
  print "  ts test | ts lint | ts build | ts fmt | ts fmt-check"
  print "  rs publish-dry-run | rs publish       crates in dependency order (facade dyn-rt last)"
  print "  ts publish-dry-run | ts publish       npm packages in dependency order (facade @dyn-rt/dyn-rt last)"
  print "  publish-dry-run | publish             both ecosystems, in order"
  print "  <module-dir> <command>                 per-module: e.g. libs/rust/uri test"
  print "    (any dir with a tasks.nu; commands: test|lint|build|fmt|fmt-check|check|publish-dry-run|publish)"
  print "  publish needs a clean tree, CARGO_REGISTRY_TOKEN / NPM_TOKEN in env, and"
  print "  dependencies already on the registry (publish-dry-run of later crates assumes earlier ones exist)"
}

# refuse to publish from a dirty tree
def assert-clean-tree [] {
  let dirty = (^git status --porcelain | str trim)
  if not ($dirty | is-empty) {
    print "error: working tree is dirty — commit or stash before publishing"
    exit 1
  }
}

# All workspace packages must share ONE version before publishing: pnpm
# substitutes workspace:* with the dependency's version at publish time, so
# a mixed-version tree publishes inconsistent dependency pins (this is how
# @dyn-rt/manipulation@2.0.0 ended up pinning @dyn-rt/reflect@1.0.0).
def assert-uniform-version [] {
  let versions = (pnpm -r exec node -e "console.log(require('./package.json').version)" | lines | where { $in != "" } | uniq)
  if ($versions | length) != 1 {
    print $"error: workspace packages have mixed versions: ($versions | str join ', ') — bump them all to one version before publishing"
    exit 1
  }
}

# publish one crate, skipping it when that version is already on the registry
# (makes `rs publish` resumable after a partial run)
def rs-publish-one [c: string] {
  let res = (do -i { cargo publish -p $c } | complete)
  if $res.exit_code == 0 {
    print $"published ($c)"
  } else if ($res.stderr | str contains "already exists on crates.io index") {
    print $"skip ($c) — version already published"
  } else if ($res.stderr | str contains "must be set to `true`") {
    print $"skip ($c) — publish=false, dev-only crate"
  } else {
    print $res.stderr
    exit $res.exit_code
  }
}

# extra pnpm publish args: npm 2FA accounts need a one-time password per run —
# set NPM_OTP in the environment when running ./taskw ts publish
def ts-publish-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

# publish one npm package (build first so dist/ is packed), skipping versions
# already on the registry (resumable after a partial run)
def ts-publish-one [p: string] {
  pnpm --filter $p build
  let res = (do -i { pnpm --filter $p publish --no-git-checks --access public ...(ts-publish-args) } | complete)
  if $res.exit_code == 0 and not ($res.stdout | str contains "no new packages") {
    print $"published ($p)"
  } else if ($res.exit_code == 0) or ($res.stderr | str contains "Cannot publish over previously published version") {
    print $"skip ($p) — version already published"
  } else {
    print $res.stderr
    exit $res.exit_code
  }
}

# cargo publish / pnpm publish hit the network (no --offline here); order is
# topological over the modules' dyn-rt deps so each registry dep exists by the
# time its dependent is published; the facade goes last.
def rs-publish-order [] {
  [
    dyn-rt-reflect-derive dyn-rt-reflect dyn-rt-uri dyn-rt-comrak-markdown
    dyn-rt-jsonpath dyn-rt-manipulation dyn-rt-uri-matcher dyn-rt-metadatamodel
    dyn-rt-test-support dyn-rt-jupyter-protocol dyn-rt-jupyter-server
    dyn-rt-md-directive dyn-rt-jupyter-client dyn-rt-md-uri-router-kernel
    dyn-rt-fn-kernel dyn-rt-key-router-kernel dyn-rt-manipulation-kernel
    dyn-rt-stack dyn-rt
  ]
}

def ts-publish-order [] {
  [
    "@dyn-rt/reflect" "@dyn-rt/jsonpath" "@dyn-rt/manipulation"
    "@dyn-rt/metadatamodel" "@dyn-rt/markdown" "@dyn-rt/uri" "@dyn-rt/uri-matcher"
    "@dyn-rt/md-directive" "@dyn-rt/jupyter-protocol" "@dyn-rt/jupyter-server"
    "@dyn-rt/jupyter-client" "@dyn-rt/md-uri-router-kernel" "@dyn-rt/fn-kernel"
    "@dyn-rt/key-router-kernel" "@dyn-rt/manipulation-kernel" "@dyn-rt/stack"
    "@dyn-rt/js-eval-kernel" "@dyn-rt/dyn-rt"
  ]
}

export def main [...args: string] {
  if ($args | is-empty) {
    print-usage
    return
  }
  # per-module dispatch: first arg is a directory containing tasks.nu
  let first = $args | first
  let leaf = $env.FILE_PWD | path join $first | path join "tasks.nu"
  if ($leaf | path exists) {
    let nu_bin = ($env | get -o TASKW_NU) | default "nu"
    ^$nu_bin $leaf ...($args | skip 1)
    return
  }
  # global tasks
  match ($args | str join " ") {
    "check" => {
      cargo test --workspace --offline
      cargo clippy --workspace --all-targets --offline
      cargo fmt --all --check
      pnpm -r test
      pnpm -r lint
      pnpm -r build
      pnpm exec prettier --check .
    }
    "rs test" => { cargo test --workspace --offline }
    "rs lint" => { cargo clippy --workspace --all-targets --offline }
    "rs build" => { cargo build --workspace --offline }
    "rs fmt" => { cargo fmt --all }
    "rs fmt-check" => { cargo fmt --all --check }
    "ts test" => { pnpm -r test }
    "ts lint" => { pnpm -r lint }
    "ts build" => { pnpm -r build }
    "ts fmt" => { pnpm exec prettier --write . }
    "ts fmt-check" => { pnpm exec prettier --check . }
    "rs publish-dry-run" => { for c in (rs-publish-order) { cargo publish -p $c --dry-run } }
    "rs publish" => { assert-clean-tree; for c in (rs-publish-order) { rs-publish-one $c } }
    "ts publish-dry-run" => { for p in (ts-publish-order) { pnpm --filter $p build; pnpm --filter $p publish --dry-run --no-git-checks --access public ...(ts-publish-args) } }
    "ts publish" => { assert-clean-tree; assert-uniform-version; for p in (ts-publish-order) { ts-publish-one $p } }
    "publish-dry-run" => {
      for c in (rs-publish-order) { cargo publish -p $c --dry-run }
      for p in (ts-publish-order) { pnpm --filter $p build; pnpm --filter $p publish --dry-run --no-git-checks --access public ...(ts-publish-args) }
    }
    "publish" => {
      assert-clean-tree
      assert-uniform-version
      for c in (rs-publish-order) { rs-publish-one $c }
      for p in (ts-publish-order) { ts-publish-one $p }
    }
    _ => { print-usage }
  }
}
