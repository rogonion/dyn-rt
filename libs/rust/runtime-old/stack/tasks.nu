# Tasks for libs/rust/runtime/stack (crate dyn-rt-stack). Run from the repo root:
#   ./taskw libs/rust/runtime/stack test        (or directly: nu libs/rust/runtime/stack/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-stack --offline }
    "lint" => { cargo clippy -p dyn-rt-stack --all-targets --offline }
    "build" => { cargo build -p dyn-rt-stack --offline }
    "fmt" => { cargo fmt -p dyn-rt-stack }
    "fmt-check" => { cargo fmt -p dyn-rt-stack -- --check }
    "check" => { cargo test -p dyn-rt-stack --offline; cargo clippy -p dyn-rt-stack --all-targets --offline; cargo fmt -p dyn-rt-stack -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-stack --dry-run }
    "publish" => { cargo publish -p dyn-rt-stack }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/stack test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
