# Tasks for libs/rust/metadatamodel (crate dyn-rt-metadatamodel). Run from the repo root:
#   ./taskw libs/rust/metadatamodel test        (or directly: nu libs/rust/metadatamodel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-metadatamodel --offline }
    "lint" => { cargo clippy -p dyn-rt-metadatamodel --all-targets --offline }
    "build" => { cargo build -p dyn-rt-metadatamodel --offline }
    "fmt" => { cargo fmt -p dyn-rt-metadatamodel }
    "fmt-check" => { cargo fmt -p dyn-rt-metadatamodel -- --check }
    "check" => { cargo test -p dyn-rt-metadatamodel --offline; cargo clippy -p dyn-rt-metadatamodel --all-targets --offline; cargo fmt -p dyn-rt-metadatamodel -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-metadatamodel --dry-run }
    "publish" => { cargo publish -p dyn-rt-metadatamodel }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/metadatamodel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
