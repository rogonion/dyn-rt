# Tasks for libs/rust/jsonpath (crate dyn-rt-jsonpath). Run from the repo root:
#   ./taskw libs/rust/jsonpath test        (or directly: nu libs/rust/jsonpath/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-jsonpath --offline }
    "lint" => { cargo clippy -p dyn-rt-jsonpath --all-targets --offline }
    "build" => { cargo build -p dyn-rt-jsonpath --offline }
    "fmt" => { cargo fmt -p dyn-rt-jsonpath }
    "fmt-check" => { cargo fmt -p dyn-rt-jsonpath -- --check }
    "check" => { cargo test -p dyn-rt-jsonpath --offline; cargo clippy -p dyn-rt-jsonpath --all-targets --offline; cargo fmt -p dyn-rt-jsonpath -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-jsonpath --dry-run }
    "publish" => { cargo publish -p dyn-rt-jsonpath }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/jsonpath test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
