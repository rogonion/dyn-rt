# Tasks for libs/typescript/runtime/jupyter-protocol (package @dyn-rt/jupyter-protocol). Run from the repo root:
#   ./taskw libs/typescript/runtime/jupyter-protocol test        (or directly: nu libs/typescript/runtime/jupyter-protocol/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/jupyter-protocol test }
    "lint" => { pnpm --filter @dyn-rt/jupyter-protocol lint }
    "build" => { pnpm --filter @dyn-rt/jupyter-protocol build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/jupyter-protocol }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/jupyter-protocol }
    "check" => { pnpm --filter @dyn-rt/jupyter-protocol test; pnpm --filter @dyn-rt/jupyter-protocol lint; pnpm --filter @dyn-rt/jupyter-protocol build; pnpm exec prettier --check libs/typescript/runtime/jupyter-protocol }
    "publish-dry-run" => { pnpm --filter @dyn-rt/jupyter-protocol build; pnpm --filter @dyn-rt/jupyter-protocol publish --dry-run --no-git-checks --access public }
    "publish" => { pnpm --filter @dyn-rt/jupyter-protocol build; pnpm --filter @dyn-rt/jupyter-protocol publish --no-git-checks --access public }  # needs NPM_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/jupyter-protocol test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
