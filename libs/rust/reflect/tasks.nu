# Tasks for libs/rust/reflect (crate dyn-rt-reflect). Run from the repo root:
#   ./taskw libs/rust/reflect test        (or directly: nu libs/rust/reflect/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-reflect --offline }
    "lint" => { cargo clippy -p dyn-rt-reflect --all-targets --offline }
    "build" => { cargo build -p dyn-rt-reflect --offline }
    "fmt" => { cargo fmt -p dyn-rt-reflect }
    "fmt-check" => { cargo fmt -p dyn-rt-reflect -- --check }
    "check" => { cargo test -p dyn-rt-reflect --offline; cargo clippy -p dyn-rt-reflect --all-targets --offline; cargo fmt -p dyn-rt-reflect -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-reflect --dry-run }
    "publish" => { cargo publish -p dyn-rt-reflect }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/reflect test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
