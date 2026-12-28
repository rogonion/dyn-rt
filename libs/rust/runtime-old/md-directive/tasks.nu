# Tasks for libs/rust/runtime/md-directive (crate dyn-rt-md-directive). Run from the repo root:
#   ./taskw libs/rust/runtime/md-directive test        (or directly: nu libs/rust/runtime/md-directive/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-md-directive --offline }
    "lint" => { cargo clippy -p dyn-rt-md-directive --all-targets --offline }
    "build" => { cargo build -p dyn-rt-md-directive --offline }
    "fmt" => { cargo fmt -p dyn-rt-md-directive }
    "fmt-check" => { cargo fmt -p dyn-rt-md-directive -- --check }
    "check" => { cargo test -p dyn-rt-md-directive --offline; cargo clippy -p dyn-rt-md-directive --all-targets --offline; cargo fmt -p dyn-rt-md-directive -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-md-directive --dry-run }
    "publish" => { cargo publish -p dyn-rt-md-directive }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/md-directive test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
