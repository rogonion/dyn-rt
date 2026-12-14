# Tasks for libs/rust/test-support (crate dyn-rt-test-support). Run from the repo root:
#   ./taskw libs/rust/test-support test        (or directly: nu libs/rust/test-support/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-test-support --offline }
    "lint" => { cargo clippy -p dyn-rt-test-support --all-targets --offline }
    "build" => { cargo build -p dyn-rt-test-support --offline }
    "fmt" => { cargo fmt -p dyn-rt-test-support }
    "fmt-check" => { cargo fmt -p dyn-rt-test-support -- --check }
    "check" => { cargo test -p dyn-rt-test-support --offline; cargo clippy -p dyn-rt-test-support --all-targets --offline; cargo fmt -p dyn-rt-test-support -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-test-support --dry-run }
    "publish" => { cargo publish -p dyn-rt-test-support }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/test-support test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
