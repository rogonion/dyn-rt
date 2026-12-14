# Tasks for libs/typescript/uri (package @dyn-rt/uri). Run from the repo root:
#   ./taskw libs/typescript/uri test        (or directly: nu libs/typescript/uri/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/uri test }
    "lint" => { pnpm --filter @dyn-rt/uri lint }
    "build" => { pnpm --filter @dyn-rt/uri build }
    "fmt" => { pnpm exec prettier --write libs/typescript/uri }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/uri }
    "check" => { pnpm --filter @dyn-rt/uri test; pnpm --filter @dyn-rt/uri lint; pnpm --filter @dyn-rt/uri build; pnpm exec prettier --check libs/typescript/uri }
    _ => { print "usage: ./taskw libs/typescript/uri test|lint|build|fmt|fmt-check|check" }
  }
}
