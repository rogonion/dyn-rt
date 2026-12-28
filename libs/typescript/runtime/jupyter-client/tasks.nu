# Tasks for libs/typescript/runtime/jupyter-client (package @dyn-rt/jupyter-client). Run from the repo root:
#   ./taskw libs/typescript/runtime/jupyter-client test        (or directly: nu libs/typescript/runtime/jupyter-client/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/jupyter-client test }
    "lint" => { pnpm --filter @dyn-rt/jupyter-client lint }
    "build" => { pnpm --filter @dyn-rt/jupyter-client build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/jupyter-client }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/jupyter-client }
    "check" => { pnpm --filter @dyn-rt/jupyter-client test; pnpm --filter @dyn-rt/jupyter-client lint; pnpm --filter @dyn-rt/jupyter-client build; pnpm exec prettier --check libs/typescript/runtime/jupyter-client }
    "publish-dry-run" => { pnpm --filter @dyn-rt/jupyter-client build; pnpm --filter @dyn-rt/jupyter-client publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/jupyter-client build; pnpm --filter @dyn-rt/jupyter-client publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/jupyter-client test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
