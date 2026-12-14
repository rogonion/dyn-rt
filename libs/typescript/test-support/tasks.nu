# Tasks for libs/typescript/test-support (package @dyn-rt/test-support). Run from the repo root:
#   ./taskw libs/typescript/test-support test        (or directly: nu libs/typescript/test-support/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/test-support test }
    "lint" => { pnpm --filter @dyn-rt/test-support lint }
    "build" => { pnpm --filter @dyn-rt/test-support build }
    "fmt" => { pnpm exec prettier --write libs/typescript/test-support }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/test-support }
    "check" => { pnpm --filter @dyn-rt/test-support test; pnpm --filter @dyn-rt/test-support lint; pnpm --filter @dyn-rt/test-support build; pnpm exec prettier --check libs/typescript/test-support }
    "publish-dry-run" => { pnpm --filter @dyn-rt/test-support build; pnpm --filter @dyn-rt/test-support publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/test-support build; pnpm --filter @dyn-rt/test-support publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/test-support test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
