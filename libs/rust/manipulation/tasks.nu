# Tasks for libs/rust/manipulation (crate dyn-rt-manipulation). Run from the repo root:
#   ./taskw libs/rust/manipulation test        (or directly: nu libs/rust/manipulation/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-manipulation --offline }
    "lint" => { cargo clippy -p dyn-rt-manipulation --all-targets --offline }
    "build" => { cargo build -p dyn-rt-manipulation --offline }
    "fmt" => { cargo fmt -p dyn-rt-manipulation }
    "fmt-check" => { cargo fmt -p dyn-rt-manipulation -- --check }
    "check" => { cargo test -p dyn-rt-manipulation --offline; cargo clippy -p dyn-rt-manipulation --all-targets --offline; cargo fmt -p dyn-rt-manipulation -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-manipulation --dry-run }
    "publish" => { cargo publish -p dyn-rt-manipulation }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/manipulation test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
