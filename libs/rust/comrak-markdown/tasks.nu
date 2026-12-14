# Tasks for libs/rust/comrak-markdown (crate dyn-rt-comrak-markdown). Run from the repo root:
#   ./taskw libs/rust/comrak-markdown test        (or directly: nu libs/rust/comrak-markdown/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-comrak-markdown --offline }
    "lint" => { cargo clippy -p dyn-rt-comrak-markdown --all-targets --offline }
    "build" => { cargo build -p dyn-rt-comrak-markdown --offline }
    "fmt" => { cargo fmt -p dyn-rt-comrak-markdown }
    "fmt-check" => { cargo fmt -p dyn-rt-comrak-markdown -- --check }
    "check" => { cargo test -p dyn-rt-comrak-markdown --offline; cargo clippy -p dyn-rt-comrak-markdown --all-targets --offline; cargo fmt -p dyn-rt-comrak-markdown -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-comrak-markdown --dry-run }
    "publish" => { cargo publish -p dyn-rt-comrak-markdown }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/comrak-markdown test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
