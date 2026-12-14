# Tasks for packages/rust/dyn-rt (facade crate dyn-rt). Run from the repo root:
#   ./taskw packages/rust/dyn-rt test        (or directly: nu packages/rust/dyn-rt/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# Facade tests run with default features, then with --all-features (every module).
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt --offline; cargo test -p dyn-rt --offline --all-features }
    "lint" => { cargo clippy -p dyn-rt --all-targets --all-features --offline }
    "build" => { cargo build -p dyn-rt --offline --all-features }
    "fmt" => { cargo fmt -p dyn-rt }
    "fmt-check" => { cargo fmt -p dyn-rt -- --check }
    "check" => { cargo test -p dyn-rt --offline; cargo test -p dyn-rt --offline --all-features; cargo clippy -p dyn-rt --all-targets --all-features --offline; cargo fmt -p dyn-rt -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt --dry-run }
    "publish" => { cargo publish -p dyn-rt }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw packages/rust/dyn-rt test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
