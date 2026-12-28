# Tasks for libs/rust/runtime/manipulation-kernel (crate dyn-rt-manipulation-kernel). Run from the repo root:
#   ./taskw libs/rust/runtime/manipulation-kernel test        (or directly: nu libs/rust/runtime/manipulation-kernel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-manipulation-kernel --offline }
    "lint" => { cargo clippy -p dyn-rt-manipulation-kernel --all-targets --offline }
    "build" => { cargo build -p dyn-rt-manipulation-kernel --offline }
    "fmt" => { cargo fmt -p dyn-rt-manipulation-kernel }
    "fmt-check" => { cargo fmt -p dyn-rt-manipulation-kernel -- --check }
    "check" => { cargo test -p dyn-rt-manipulation-kernel --offline; cargo clippy -p dyn-rt-manipulation-kernel --all-targets --offline; cargo fmt -p dyn-rt-manipulation-kernel -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-manipulation-kernel --dry-run }
    "publish" => { cargo publish -p dyn-rt-manipulation-kernel }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/manipulation-kernel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
