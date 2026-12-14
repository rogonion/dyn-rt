# Tasks for libs/typescript/runtime/stack (package @dyn-rt/stack). Run from the repo root:
#   ./taskw libs/typescript/runtime/stack test        (or directly: nu libs/typescript/runtime/stack/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/stack test }
    "lint" => { pnpm --filter @dyn-rt/stack lint }
    "build" => { pnpm --filter @dyn-rt/stack build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/stack }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/stack }
    "check" => { pnpm --filter @dyn-rt/stack test; pnpm --filter @dyn-rt/stack lint; pnpm --filter @dyn-rt/stack build; pnpm exec prettier --check libs/typescript/runtime/stack }
    "publish-dry-run" => { pnpm --filter @dyn-rt/stack build; pnpm --filter @dyn-rt/stack publish --dry-run --no-git-checks --access public }
    "publish" => { pnpm --filter @dyn-rt/stack build; pnpm --filter @dyn-rt/stack publish --no-git-checks --access public }  # needs NPM_TOKEN; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/stack test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
