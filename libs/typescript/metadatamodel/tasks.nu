# Tasks for libs/typescript/metadatamodel (package @dyn-rt/metadatamodel). Run from the repo root:
#   ./taskw libs/typescript/metadatamodel test        (or directly: nu libs/typescript/metadatamodel/tasks.nu test)
# The root tasks.nu dispatches here when the first argument is this directory.
# npm 2FA: set NPM_OTP in the environment to pass --otp through
def ts-otp-args [] {
  let otp = ($env | get -o NPM_OTP) | default ""
  if $otp == "" { [] } else { ["--otp" $otp] }
}

export def main [...args: string] {
  match ($args | str join " ") {
    "test" => { pnpm --filter @dyn-rt/metadatamodel test }
    "lint" => { pnpm --filter @dyn-rt/metadatamodel lint }
    "build" => { pnpm --filter @dyn-rt/metadatamodel build }
    "fmt" => { pnpm exec prettier --write libs/typescript/metadatamodel }
    "fmt-check" => { pnpm exec prettier --check libs/typescript/metadatamodel }
    "check" => { pnpm --filter @dyn-rt/metadatamodel test; pnpm --filter @dyn-rt/metadatamodel lint; pnpm --filter @dyn-rt/metadatamodel build; pnpm exec prettier --check libs/typescript/metadatamodel }
    "publish-dry-run" => { pnpm --filter @dyn-rt/metadatamodel build; pnpm --filter @dyn-rt/metadatamodel publish --dry-run --no-git-checks --access public ...(ts-otp-args) }
    "publish" => { pnpm --filter @dyn-rt/metadatamodel build; pnpm --filter @dyn-rt/metadatamodel publish --no-git-checks --access public ...(ts-otp-args) }  # needs npm auth; set NPM_OTP for 2FA accounts; deps must already be published
    _ => { print "usage: ./taskw libs/typescript/metadatamodel test|lint|build|fmt|fmt-check|check|publish-dry-run|publish" }
  }
}
