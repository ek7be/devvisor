cask "devvisor" do
  version "0.1.3"

  # Devvisor updates itself through the Tauri updater, so a pinned checksum
  # would go stale on the next release. The release artifacts are published
  # by .github/workflows/release.yml; checksums.txt is attached as well.
  on_arm do
    sha256 :no_check

    url "https://github.com/ek7be/devvisor/releases/download/v#{version}/Devvisor_#{version}_aarch64.dmg"
  end
  on_intel do
    sha256 :no_check

    url "https://github.com/ek7be/devvisor/releases/download/v#{version}/Devvisor_#{version}_x64.dmg"
  end

  name "Devvisor"
  desc "Menu-bar utility for local dev servers and containers"
  homepage "https://ek7be.github.io/devvisor/"

  auto_updates true
  depends_on :macos

  app "Devvisor.app"

  # Local-only, unsigned build: drop the quarantine flag so Gatekeeper does
  # not block the first launch. Updating stays in the app via the updater.
  postflight_steps do
    run "/usr/bin/xattr",
        args: ["-dr", "com.apple.quarantine", "{{appdir}}/Devvisor.app"]
  end
end
