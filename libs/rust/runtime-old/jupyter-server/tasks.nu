# Tasks for libs/rust/runtime/jupyter-server (crate dyn-rt-jupyter-server). Run from the repo root:
#   ./taskw libs/rust/runtime/jupyter-server test        (or directly: nu libs/rust/runtime/jupyter-server/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { cargo test -p dyn-rt-jupyter-server --offline }
    "lint" => { cargo clippy -p dyn-rt-jupyter-server --all-targets --offline }
    "build" => { cargo build -p dyn-rt-jupyter-server --offline }
    "fmt" => { cargo fmt -p dyn-rt-jupyter-server }
    "fmt-check" => { cargo fmt -p dyn-rt-jupyter-server -- --check }
    "check" => { cargo test -p dyn-rt-jupyter-server --offline; cargo clippy -p dyn-rt-jupyter-server --all-targets --offline; cargo fmt -p dyn-rt-jupyter-server -- --check }
    "publish-dry-run" => { cargo publish -p dyn-rt-jupyter-server --dry-run }
    "publish" => { cargo publish -p dyn-rt-jupyter-server }  # needs CARGO_REGISTRY_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/rust/runtime/jupyter-server test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
