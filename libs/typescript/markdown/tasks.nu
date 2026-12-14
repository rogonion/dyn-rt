# Tasks for libs/typescript/markdown (package @dyn-rt/markdown). Run from the repo root:
#   ./taskw libs/typescript/markdown test        (or directly: nu libs/typescript/markdown/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/markdown test }
    "lint" => { pnpm --filter @dyn-rt/markdown lint }
    "build" => { pnpm --filter @dyn-rt/markdown build }
    "fmt" => { pnpm exec prettier --write libs/typescript/markdown }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/markdown }
    "check" => { pnpm --filter @dyn-rt/markdown test; pnpm --filter @dyn-rt/markdown lint; pnpm --filter @dyn-rt/markdown build; pnpm exec prettier --check libs/typescript/markdown }
    _ => { print "usage: ./taskw libs/typescript/markdown test|lint|build|fmt|fmt-check|check" }
  }
}
