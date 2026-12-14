# Tasks for libs/rust/uri (crate dyn-rt-uri). Run from the repo root:
#   ./taskw libs/rust/uri test        (or directly: nu libs/rust/uri/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-uri --offline }
    "lint" => { cargo clippy -p dyn-rt-uri --all-targets --offline }
    "build" => { cargo build -p dyn-rt-uri --offline }
    "fmt" => { cargo fmt -p dyn-rt-uri }
    "fmt-check" => { cargo fmt -p dyn-rt-uri -- --check }
    "check" => { cargo test -p dyn-rt-uri --offline; cargo clippy -p dyn-rt-uri --all-targets --offline; cargo fmt -p dyn-rt-uri -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-uri --dry-run }
    "publish" => { cargo publish -p dyn-rt-uri }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/uri test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
