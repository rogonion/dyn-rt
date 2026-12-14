# Tasks for libs/rust/reflect-derive (crate dyn-rt-reflect-derive). Run from the repo root:
#   ./taskw libs/rust/reflect-derive test        (or directly: nu libs/rust/reflect-derive/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-reflect-derive --offline }
    "lint" => { cargo clippy -p dyn-rt-reflect-derive --all-targets --offline }
    "build" => { cargo build -p dyn-rt-reflect-derive --offline }
    "fmt" => { cargo fmt -p dyn-rt-reflect-derive }
    "fmt-check" => { cargo fmt -p dyn-rt-reflect-derive -- --check }
    "check" => { cargo test -p dyn-rt-reflect-derive --offline; cargo clippy -p dyn-rt-reflect-derive --all-targets --offline; cargo fmt -p dyn-rt-reflect-derive -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-reflect-derive --dry-run }
    "publish" => { cargo publish -p dyn-rt-reflect-derive }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/reflect-derive test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
