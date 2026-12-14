# Tasks for packages/typescript/dyn-rt (package @dyn-rt/dyn-rt). Run from the repo root:
#   ./taskw packages/typescript/dyn-rt test        (or directly: nu packages/typescript/dyn-rt/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/dyn-rt test }
    "lint" => { pnpm --filter @dyn-rt/dyn-rt lint }
    "build" => { pnpm --filter @dyn-rt/dyn-rt build }
    "fmt" => { pnpm exec prettier --write packages/typescript/dyn-rt }
    "fmt-check" => { pnpm exec prettier --check packages/typescript/dyn-rt }
    "check" => { pnpm --filter @dyn-rt/dyn-rt test; pnpm --filter @dyn-rt/dyn-rt lint; pnpm --filter @dyn-rt/dyn-rt build; pnpm exec prettier --check packages/typescript/dyn-rt }
    "publish-dry-run" => { pnpm --filter @dyn-rt/dyn-rt build; pnpm --filter @dyn-rt/dyn-rt publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/dyn-rt build; pnpm --filter @dyn-rt/dyn-rt publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw packages/typescript/dyn-rt test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
