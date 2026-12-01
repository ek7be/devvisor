cask "devvisor" do
  version "0.1.1"

  # Devvisor updates itself through the Tauri updater, so a pinned checksum
  # would go stale on the next release. The release artifacts are published
  # by .github/workflows/release.yml; checksums.txt is attached as well.
  on_arm do
    sha256 :no_check
    url "https://github.com/ek7be/devvisor/releases/download/v#{version}/Devvisor_#{version}_aarch64.dmg",
        verified: "github.com/ek7be/devvisor/"
  end
  on_intel do
    sha256 :no_check
    url "https://github.com/ek7be/devvisor/releases/download/v#{version}/Devvisor_#{version}_x86_64.dmg",
        verified: "github.com/ek7be/devvisor/"
  end

  auto_updates true

  name "Devvisor"
  desc "Menu-bar utility for local dev servers and containers"
  homepage "https://ek7be.github.io/devvisor/"

  app "Devvisor.app"

  # Local-only, unsigned build: drop the quarantine flag so Gatekeeper does
  # not block the first launch. Updating stays in the app via the updater.
  post_install do |cask|
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", cask.staged_path/"Devvisor.app"]
  end
end
