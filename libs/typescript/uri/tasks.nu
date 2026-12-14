# Tasks for libs/typescript/uri (package @dyn-rt/uri). Run from the repo root:
#   ./taskw libs/typescript/uri test        (or directly: nu libs/typescript/uri/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/uri test }
    "lint" => { pnpm --filter @dyn-rt/uri lint }
    "build" => { pnpm --filter @dyn-rt/uri build }
    "fmt" => { pnpm exec prettier --write libs/typescript/uri }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/uri }
    "check" => { pnpm --filter @dyn-rt/uri test; pnpm --filter @dyn-rt/uri lint; pnpm --filter @dyn-rt/uri build; pnpm exec prettier --check libs/typescript/uri }
    "publish-dry-run" => { pnpm --filter @dyn-rt/uri build; pnpm --filter @dyn-rt/uri publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/uri build; pnpm --filter @dyn-rt/uri publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/uri test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
