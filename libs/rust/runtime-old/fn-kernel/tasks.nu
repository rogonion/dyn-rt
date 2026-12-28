# Tasks for libs/rust/runtime/fn-kernel (crate dyn-rt-fn-kernel). Run from the repo root:
#   ./taskw libs/rust/runtime/fn-kernel test        (or directly: nu libs/rust/runtime/fn-kernel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-fn-kernel --offline }
    "lint" => { cargo clippy -p dyn-rt-fn-kernel --all-targets --offline }
    "build" => { cargo build -p dyn-rt-fn-kernel --offline }
    "fmt" => { cargo fmt -p dyn-rt-fn-kernel }
    "fmt-check" => { cargo fmt -p dyn-rt-fn-kernel -- --check }
    "check" => { cargo test -p dyn-rt-fn-kernel --offline; cargo clippy -p dyn-rt-fn-kernel --all-targets --offline; cargo fmt -p dyn-rt-fn-kernel -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-fn-kernel --dry-run }
    "publish" => { cargo publish -p dyn-rt-fn-kernel }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/fn-kernel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
