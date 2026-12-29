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

    caveats <<~EOS
      Start Deep Field from Applications.
      To start it when you sign in:
        deepfield login on
    EOS
  end
  on_linux do
    # the three programs find each other and the Earth maps beside them in the unpacked folder
    binary "DeepField-#{version}-Linux-#{arch}/deepfield"
    binary "DeepField-#{version}-Linux-#{arch}/deepfield-wallpaper"
    binary "DeepField-#{version}-Linux-#{arch}/deepfield-settings"

    # The app launcher's entry and icon. The entry names the links in Homebrew's bin, because that
    # folder is often not on the graphical session's PATH and the Caskroom's path changes at each
    # upgrade. Copies replace what is there, so an entry made by hand does not stop an upgrade.
    postflight_steps do
      inreplace "DeepField-{{version}}-Linux-{{arch}}/com.narrowstacks.DeepField.desktop",
                /^(Try)?Exec=/, "\\0{{HOMEBREW_PREFIX}}/bin/"
      copy "DeepField-{{version}}-Linux-{{arch}}/com.narrowstacks.DeepField.desktop",
           ".local/share/applications/com.narrowstacks.DeepField.desktop", target_base: :home
      copy "DeepField-{{version}}-Linux-{{arch}}/com.narrowstacks.DeepField.png",
           ".local/share/icons/hicolor/512x512/apps/com.narrowstacks.DeepField.png", target_base: :home
    end
    uninstall_postflight_steps do
      remove [
        ".local/share/applications/com.narrowstacks.DeepField.desktop",
        ".local/share/icons/hicolor/512x512/apps/com.narrowstacks.DeepField.png",
      ], base: :home
    end

    zap trash: [
      "~/.cache/deepfield",
      "~/.config/autostart/deepfield.desktop",
      "~/.config/deepfield",
      "~/.local/share/plasma/wallpapers/org.deepfield.wallpaper",
      "~/.local/state/deepfield",
    ]

    caveats <<~EOS
      Start Deep Field from your app launcher, or with:
        deepfield-wallpaper
      To start it when you sign in:
        deepfield login on
    EOS
  end
end
