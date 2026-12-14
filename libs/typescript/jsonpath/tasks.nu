# Tasks for libs/typescript/jsonpath (package @dyn-rt/jsonpath). Run from the repo root:
#   ./taskw libs/typescript/jsonpath test        (or directly: nu libs/typescript/jsonpath/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/jsonpath test }
    "lint" => { pnpm --filter @dyn-rt/jsonpath lint }
    "build" => { pnpm --filter @dyn-rt/jsonpath build }
    "fmt" => { pnpm exec prettier --write libs/typescript/jsonpath }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/jsonpath }
    "check" => { pnpm --filter @dyn-rt/jsonpath test; pnpm --filter @dyn-rt/jsonpath lint; pnpm --filter @dyn-rt/jsonpath build; pnpm exec prettier --check libs/typescript/jsonpath }
    "publish-dry-run" => { pnpm --filter @dyn-rt/jsonpath build; pnpm --filter @dyn-rt/jsonpath publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/jsonpath build; pnpm --filter @dyn-rt/jsonpath publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/jsonpath test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
