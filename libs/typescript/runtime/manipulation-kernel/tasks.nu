# Tasks for libs/typescript/runtime/manipulation-kernel (package @dyn-rt/manipulation-kernel). Run from the repo root:
#   ./taskw libs/typescript/runtime/manipulation-kernel test        (or directly: nu libs/typescript/runtime/manipulation-kernel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/manipulation-kernel test }
    "lint" => { pnpm --filter @dyn-rt/manipulation-kernel lint }
    "build" => { pnpm --filter @dyn-rt/manipulation-kernel build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/manipulation-kernel }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/manipulation-kernel }
    "check" => { pnpm --filter @dyn-rt/manipulation-kernel test; pnpm --filter @dyn-rt/manipulation-kernel lint; pnpm --filter @dyn-rt/manipulation-kernel build; pnpm exec prettier --check libs/typescript/runtime/manipulation-kernel }
    "publish-dry-run" => { pnpm --filter @dyn-rt/manipulation-kernel build; pnpm --filter @dyn-rt/manipulation-kernel publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/manipulation-kernel build; pnpm --filter @dyn-rt/manipulation-kernel publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/manipulation-kernel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
