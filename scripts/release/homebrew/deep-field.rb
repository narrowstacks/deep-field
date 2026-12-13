# The Homebrew cask for Deep Field, for macOS and Linux. The Release workflow fills in the version
# and checksums (scripts/release/homebrew.sh) and pushes the result to
# narrowstacks/homebrew-deep-field as Casks/deep-field.rb on every stable release.
cask "deep-field" do
  arch arm: "arm64", intel: "x86_64"

  version "@VERSION@"
  sha256 arm:          "@SHA256_MAC@",
         intel:        "@SHA256_MAC@",
         arm64_linux:  "@SHA256_LINUX_ARM64@",
         x86_64_linux: "@SHA256_LINUX_X86_64@"

  on_macos do
    # one universal DMG for both architectures
    url "https://github.com/narrowstacks/deep-field/releases/download/v#{version}/DeepField.dmg"
  end
  on_linux do
    url "https://github.com/narrowstacks/deep-field/releases/download/v#{version}/DeepField-#{version}-Linux-#{arch}.tar.gz"
  end

  name "Deep Field"
  desc "Animated, pixel-dithered space scenes as the desktop wallpaper"
  homepage "https://deepfield.narrowstacks.dev/"

  livecheck do
    url :url
    strategy :github_latest
  end

  on_macos do
    depends_on macos: :sonoma

    # Sparkle updates the app in place, so brew leaves it to Sparkle unless asked (--greedy)
    auto_updates true

    app "DeepField.app"
    binary "#{appdir}/DeepField.app/Contents/MacOS/DeepField", target: "deepfield"

    uninstall quit: "com.narrowstacks.DeepField"

    zap trash: [
      "~/Library/Application Support/DeepField",
      "~/Library/Caches/com.narrowstacks.DeepField",
      "~/Library/Caches/DeepField",
      "~/Library/HTTPStorages/com.narrowstacks.DeepField",
      "~/Library/Logs/DeepField",
      "~/Library/Preferences/com.narrowstacks.DeepField.plist",
    ]
  end
  on_linux do
    # the three programs find each other and the Earth maps beside them in the unpacked folder
    binary "DeepField-#{version}-Linux-#{arch}/deepfield"
    binary "DeepField-#{version}-Linux-#{arch}/deepfield-wallpaper"
    binary "DeepField-#{version}-Linux-#{arch}/deepfield-settings"

    zap trash: [
      "~/.cache/deepfield",
      "~/.config/autostart/deepfield.desktop",
      "~/.config/deepfield",
      "~/.local/share/plasma/wallpapers/org.deepfield.wallpaper",
      "~/.local/state/deepfield",
    ]
  end

  caveats <<~EOS
    Start Deep Field with:
      deepfield-wallpaper
    To start it when you sign in:
      deepfield login on
  EOS
end
