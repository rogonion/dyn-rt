# Tasks for libs/typescript/uri-matcher (package @dyn-rt/uri-matcher). Run from the repo root:
#   ./taskw libs/typescript/uri-matcher test        (or directly: nu libs/typescript/uri-matcher/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/uri-matcher test }
    "lint" => { pnpm --filter @dyn-rt/uri-matcher lint }
    "build" => { pnpm --filter @dyn-rt/uri-matcher build }
    "fmt" => { pnpm exec prettier --write libs/typescript/uri-matcher }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/uri-matcher }
    "check" => { pnpm --filter @dyn-rt/uri-matcher test; pnpm --filter @dyn-rt/uri-matcher lint; pnpm --filter @dyn-rt/uri-matcher build; pnpm exec prettier --check libs/typescript/uri-matcher }
    "publish-dry-run" => { pnpm --filter @dyn-rt/uri-matcher build; pnpm --filter @dyn-rt/uri-matcher publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/uri-matcher build; pnpm --filter @dyn-rt/uri-matcher publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/uri-matcher test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
