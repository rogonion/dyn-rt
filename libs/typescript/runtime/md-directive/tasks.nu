# Tasks for libs/typescript/runtime/md-directive (package @dyn-rt/md-directive). Run from the repo root:
#   ./taskw libs/typescript/runtime/md-directive test        (or directly: nu libs/typescript/runtime/md-directive/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/md-directive test }
    "lint" => { pnpm --filter @dyn-rt/md-directive lint }
    "build" => { pnpm --filter @dyn-rt/md-directive build }
    "fmt" => { pnpm exec prettier --write libs/typescript/runtime/md-directive }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/runtime/md-directive }
    "check" => { pnpm --filter @dyn-rt/md-directive test; pnpm --filter @dyn-rt/md-directive lint; pnpm --filter @dyn-rt/md-directive build; pnpm exec prettier --check libs/typescript/runtime/md-directive }
    "publish-dry-run" => { pnpm --filter @dyn-rt/md-directive build; pnpm --filter @dyn-rt/md-directive publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/md-directive build; pnpm --filter @dyn-rt/md-directive publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/runtime/md-directive test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
