# Tasks for libs/rust/runtime/jupyter-client (crate dyn-rt-jupyter-client). Run from the repo root:
#   ./taskw libs/rust/runtime/jupyter-client test        (or directly: nu libs/rust/runtime/jupyter-client/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-jupyter-client --offline }
    "lint" => { cargo clippy -p dyn-rt-jupyter-client --all-targets --offline }
    "build" => { cargo build -p dyn-rt-jupyter-client --offline }
    "fmt" => { cargo fmt -p dyn-rt-jupyter-client }
    "fmt-check" => { cargo fmt -p dyn-rt-jupyter-client -- --check }
    "check" => { cargo test -p dyn-rt-jupyter-client --offline; cargo clippy -p dyn-rt-jupyter-client --all-targets --offline; cargo fmt -p dyn-rt-jupyter-client -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-jupyter-client --dry-run }
    "publish" => { cargo publish -p dyn-rt-jupyter-client }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/jupyter-client test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
