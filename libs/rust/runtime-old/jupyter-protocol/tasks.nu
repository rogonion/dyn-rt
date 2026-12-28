# Tasks for libs/rust/runtime/jupyter-protocol (crate dyn-rt-jupyter-protocol). Run from the repo root:
#   ./taskw libs/rust/runtime/jupyter-protocol test        (or directly: nu libs/rust/runtime/jupyter-protocol/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-jupyter-protocol --offline }
    "lint" => { cargo clippy -p dyn-rt-jupyter-protocol --all-targets --offline }
    "build" => { cargo build -p dyn-rt-jupyter-protocol --offline }
    "fmt" => { cargo fmt -p dyn-rt-jupyter-protocol }
    "fmt-check" => { cargo fmt -p dyn-rt-jupyter-protocol -- --check }
    "check" => { cargo test -p dyn-rt-jupyter-protocol --offline; cargo clippy -p dyn-rt-jupyter-protocol --all-targets --offline; cargo fmt -p dyn-rt-jupyter-protocol -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-jupyter-protocol --dry-run }
    "publish" => { cargo publish -p dyn-rt-jupyter-protocol }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/jupyter-protocol test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
