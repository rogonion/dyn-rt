# Tasks for libs/rust/runtime/md-uri-router-kernel (crate dyn-rt-md-uri-router-kernel). Run from the repo root:
#   ./taskw libs/rust/runtime/md-uri-router-kernel test        (or directly: nu libs/rust/runtime/md-uri-router-kernel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-md-uri-router-kernel --offline }
    "lint" => { cargo clippy -p dyn-rt-md-uri-router-kernel --all-targets --offline }
    "build" => { cargo build -p dyn-rt-md-uri-router-kernel --offline }
    "fmt" => { cargo fmt -p dyn-rt-md-uri-router-kernel }
    "fmt-check" => { cargo fmt -p dyn-rt-md-uri-router-kernel -- --check }
    "check" => { cargo test -p dyn-rt-md-uri-router-kernel --offline; cargo clippy -p dyn-rt-md-uri-router-kernel --all-targets --offline; cargo fmt -p dyn-rt-md-uri-router-kernel -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-md-uri-router-kernel --dry-run }
    "publish" => { cargo publish -p dyn-rt-md-uri-router-kernel }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/md-uri-router-kernel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
