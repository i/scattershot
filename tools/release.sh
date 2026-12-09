#!/usr/bin/env bash
# Builds Scattershot.app as a universal macOS bundle, publishes it as a GitHub
# release of i/scattershot, and points the i/tap Homebrew cask at it.
#
# Usage: tools/release.sh 0.2.0
#
# Needs: a clean main in sync with origin, the aarch64 and x86_64 Apple
# targets for the pinned toolchain, `gh` logged in with access to both repos,
# and the signing identity below (keychain and password files are outside the
# repo; see docs/RELEASING.md).
set -euo pipefail

version="${1:?usage: tools/release.sh <version>}"
tag="v${version}"
repo="i/scattershot"
tap="i/homebrew-tap"
root="$(git rev-parse --show-toplevel)"
cd "$root"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "release: the working tree is not clean" >&2
  exit 1
fi
git fetch -q origin main
if [[ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]]; then
  echo "release: HEAD is not origin/main" >&2
  exit 1
fi
if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
  echo "release: ${tag} already exists" >&2
  exit 1
fi

# One certificate signs every release. macOS keys Screen Recording permission
# for an app by its bundle ID and signer, so the permission survives upgrades.
identity="${SCATTERSHOT_SIGNING_IDENTITY:-Scattershot Code Signing}"
signing_dir="${SCATTERSHOT_SIGNING_DIR:-$HOME/.config/scattershot/signing}"
keychain="$HOME/Library/Keychains/scattershot-signing.keychain-db"
security unlock-keychain -p "$(cat "$signing_dir/keychain.password")" "$keychain"
if ! security find-identity -v -p codesigning | grep -qF "\"${identity}\""; then
  echo "release: no valid code signing identity \"${identity}\"" >&2
  exit 1
fi

current="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
if [[ "$current" != "$version" ]]; then
  sed -i '' "s/^version = \"${current}\"$/version = \"${version}\"/" Cargo.toml
  cargo update -w -q
  git commit -q -am "Release ${tag}"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build -q --release --locked -p scattershot --target "$target"
done

app="$work/Scattershot.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/macos/AppIcon.icns "$app/Contents/Resources/"
sed "s/@VERSION@/${version}/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"
lipo -create -output "$app/Contents/MacOS/scattershot" \
  target/aarch64-apple-darwin/release/scattershot \
  target/x86_64-apple-darwin/release/scattershot
# Signing the bundle also signs its executable, which replaces the linker's
# ad-hoc signature on the arm64 half.
codesign --force --sign "$identity" "$app"
codesign --verify --strict "$app"
requirement="$(codesign -d -r- "$app" 2>&1)"
if [[ "$requirement" != *'identifier "sh.scattershot"'* || "$requirement" != *'certificate leaf'* ]]; then
  echo "release: the app is not signed as sh.scattershot with a certificate" >&2
  exit 1
fi

archive="Scattershot-${version}.zip"
ditto -c -k --keepParent "$app" "$work/$archive"
sha="$(shasum -a 256 "$work/$archive" | cut -d' ' -f1)"

git tag -a "$tag" -m "Scattershot ${tag}"
git push -q origin main "$tag"
gh release create "$tag" "$work/$archive" --repo "$repo" --title "Scattershot ${tag}" \
  --notes "Scattershot.app, universal (Apple silicon and Intel). Install with \`brew install --cask i/tap/scattershot\`."
asset_id="$(gh api "repos/${repo}/releases/tags/${tag}" --jq ".assets[] | select(.name == \"${archive}\") | .id")"

gh repo clone "$tap" "$work/tap" -- -q
cask="$work/tap/Casks/scattershot.rb"
mkdir -p "$(dirname "$cask")"
cat > "$cask" <<EOF
cask "scattershot" do
  version "${version}"
  sha256 "${sha}"

  # The repository is private, so the release asset is fetched through the
  # GitHub API with the installing user's token.
  url "https://api.github.com/repos/${repo}/releases/assets/${asset_id}",
      header: [
        "Accept: application/octet-stream",
        "Authorization: Bearer #{ENV.fetch("HOMEBREW_GITHUB_API_TOKEN", "")}",
      ]
  name "Scattershot"
  desc "Screenshot annotator that turns UI touch-ups into instructions for coding agents"
  homepage "https://github.com/${repo}"

  depends_on macos: :sonoma

  app "Scattershot.app"
  binary "#{appdir}/Scattershot.app/Contents/MacOS/scattershot"

  # Homebrew quarantines what it downloads, and Gatekeeper moves a quarantined
  # app that has no Apple Developer ID signature to the Trash.
  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/Scattershot.app"]
  end

  # Quitting lets the daemon give back any macOS screenshot shortcuts it took
  # over; on upgrade, Homebrew opens the new version again afterwards.
  uninstall quit: "sh.scattershot"

  zap trash: [
    "~/Library/Application Support/Scattershot",
    "~/Library/Logs/Scattershot.log",
  ]

  caveats <<~EOS
    Run "open -a Scattershot" once to start it. It runs in the background and
    starts at every login. Press Cmd+Shift+2 to capture, and run
    "scattershot config" to change the shortcut and other settings.
  EOS
end
EOF
git -C "$work/tap" rm -q --ignore-unmatch Formula/scattershot.rb
git -C "$work/tap" add Casks/scattershot.rb
git -C "$work/tap" commit -q -m "scattershot ${version}"
git -C "$work/tap" push -q

echo "released ${tag}: ${archive} (${sha})"
