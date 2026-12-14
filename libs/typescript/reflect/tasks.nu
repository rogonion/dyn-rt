# Tasks for libs/typescript/reflect (package @dyn-rt/reflect). Run from the repo root:
#   ./taskw libs/typescript/reflect test        (or directly: nu libs/typescript/reflect/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/reflect test }
    "lint" => { pnpm --filter @dyn-rt/reflect lint }
    "build" => { pnpm --filter @dyn-rt/reflect build }
    "fmt" => { pnpm exec prettier --write libs/typescript/reflect }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/reflect }
    "check" => { pnpm --filter @dyn-rt/reflect test; pnpm --filter @dyn-rt/reflect lint; pnpm --filter @dyn-rt/reflect build; pnpm exec prettier --check libs/typescript/reflect }
    "publish-dry-run" => { pnpm --filter @dyn-rt/reflect build; pnpm --filter @dyn-rt/reflect publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/reflect build; pnpm --filter @dyn-rt/reflect publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/reflect test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
