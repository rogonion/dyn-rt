# Tasks for libs/typescript/runtime/md-directive (package @dyn-rt/md-directive). Run from the repo root:
#   ./taskw libs/typescript/runtime/md-directive test        (or directly: nu libs/typescript/runtime/md-directive/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/md-directive test }
    "lint" => { pnpm --filter @dyn-rt/md-directive lint }
    "build" => { pnpm --filter @dyn-rt/md-directive build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/md-directive }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/md-directive }
    "check" => { pnpm --filter @dyn-rt/md-directive test; pnpm --filter @dyn-rt/md-directive lint; pnpm --filter @dyn-rt/md-directive build; pnpm exec prettier --check libs/typescript/runtime/md-directive }
    _ => { print "usage: ./taskw libs/typescript/runtime/md-directive test|lint|build|fmt|fmt-check|check" }
  }
}
