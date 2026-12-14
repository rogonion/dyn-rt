# dyn-rt task runner (nushell). Usage: `nu tasks.nu <task>` from the repo root.
#
#   nu tasks.nu rs test        cargo test --workspace --offline
#   nu tasks.nu rs lint        cargo clippy --workspace --all-targets --offline
#   nu tasks.nu rs build       cargo build --workspace --offline
#   nu tasks.nu rs fmt          cargo fmt --all
#   nu tasks.nu rs fmt-check    cargo fmt --all --check
#   nu tasks.nu ts test         pnpm -r test
#   nu tasks.nu ts lint         pnpm -r lint
#   nu tasks.nu ts build        pnpm -r build
#   nu tasks.nu ts fmt          prettier --write .
#   nu tasks.nu ts fmt-check    prettier --check .
#   nu tasks.nu check           everything above (CI-style sweep)
#
# cargo runs with --offline by repo convention (the cargo caches are warm;
# network is only for pnpm installs).

export def main [...args: string] {
  let task = $args | str join " "
  match $task {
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
    "check" => {
      cargo test --workspace --offline
      cargo clippy --workspace --all-targets --offline
      cargo fmt --all --check
      pnpm -r test
      pnpm -r lint
      pnpm -r build
      pnpm exec prettier --check .
    }
    _ => {
      print "dyn-rt tasks (run from repo root: `nu tasks.nu <task>`):"
      print "  rs test | rs lint | rs build | rs fmt | rs fmt-check"
      print "  ts test | ts lint | ts build | ts fmt | ts fmt-check"
      print "  check   — all of the above"
    }
  }
}
