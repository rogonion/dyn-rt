# Tasks for libs/rust/uri-matcher (crate dyn-rt-uri-matcher). Run from the repo root:
#   ./taskw libs/rust/uri-matcher test        (or directly: nu libs/rust/uri-matcher/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-uri-matcher --offline }
    "lint" => { cargo clippy -p dyn-rt-uri-matcher --all-targets --offline }
    "build" => { cargo build -p dyn-rt-uri-matcher --offline }
    "fmt" => { cargo fmt -p dyn-rt-uri-matcher }
    "fmt-check" => { cargo fmt -p dyn-rt-uri-matcher -- --check }
    "check" => { cargo test -p dyn-rt-uri-matcher --offline; cargo clippy -p dyn-rt-uri-matcher --all-targets --offline; cargo fmt -p dyn-rt-uri-matcher -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-uri-matcher --dry-run }
    "publish" => { cargo publish -p dyn-rt-uri-matcher }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/uri-matcher test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
