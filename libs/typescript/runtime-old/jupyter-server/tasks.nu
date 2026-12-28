# Tasks for libs/typescript/runtime/jupyter-server (package @dyn-rt/jupyter-server). Run from the repo root:
#   ./taskw libs/typescript/runtime/jupyter-server test        (or directly: nu libs/typescript/runtime/jupyter-server/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/jupyter-server test }
    "lint" => { pnpm --filter @dyn-rt/jupyter-server lint }
    "build" => { pnpm --filter @dyn-rt/jupyter-server build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/jupyter-server }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/jupyter-server }
    "check" => { pnpm --filter @dyn-rt/jupyter-server test; pnpm --filter @dyn-rt/jupyter-server lint; pnpm --filter @dyn-rt/jupyter-server build; pnpm exec prettier --check libs/typescript/runtime/jupyter-server }
    "publish-dry-run" => { pnpm --filter @dyn-rt/jupyter-server build; pnpm --filter @dyn-rt/jupyter-server publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/jupyter-server build; pnpm --filter @dyn-rt/jupyter-server publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/jupyter-server test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
