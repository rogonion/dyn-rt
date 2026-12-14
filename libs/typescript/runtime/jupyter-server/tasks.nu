# Tasks for libs/typescript/runtime/jupyter-server (package @dyn-rt/jupyter-server). Run from the repo root:
#   ./taskw libs/typescript/runtime/jupyter-server test        (or directly: nu libs/typescript/runtime/jupyter-server/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/jupyter-server test }
    "lint" => { pnpm --filter @dyn-rt/jupyter-server lint }
    "build" => { pnpm --filter @dyn-rt/jupyter-server build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/jupyter-server }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/jupyter-server }
    "check" => { pnpm --filter @dyn-rt/jupyter-server test; pnpm --filter @dyn-rt/jupyter-server lint; pnpm --filter @dyn-rt/jupyter-server build; pnpm exec prettier --check libs/typescript/runtime/jupyter-server }
    _ => { print "usage: ./taskw libs/typescript/runtime/jupyter-server test|lint|build|fmt|fmt-check|check" }
  }
}
