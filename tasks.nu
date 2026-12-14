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
  print "  <module-dir> <command>                 per-module: e.g. libs/rust/uri test"
  print "    (any dir with a tasks.nu; commands: test|lint|build|fmt|fmt-check|check)"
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
    _ => { print-usage }
  }
}
