# Tasks for libs/typescript/metadatamodel (package @dyn-rt/metadatamodel). Run from the repo root:
#   ./taskw libs/typescript/metadatamodel test        (or directly: nu libs/typescript/metadatamodel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/metadatamodel test }
    "lint" => { pnpm --filter @dyn-rt/metadatamodel lint }
    "build" => { pnpm --filter @dyn-rt/metadatamodel build }
    "fmt" => { pnpm exec prettier --write libs/typescript/metadatamodel }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/metadatamodel }
    "check" => { pnpm --filter @dyn-rt/metadatamodel test; pnpm --filter @dyn-rt/metadatamodel lint; pnpm --filter @dyn-rt/metadatamodel build; pnpm exec prettier --check libs/typescript/metadatamodel }
    _ => { print "usage: ./taskw libs/typescript/metadatamodel test|lint|build|fmt|fmt-check|check" }
  }
}
