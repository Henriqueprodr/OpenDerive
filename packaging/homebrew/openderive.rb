# Goes in github.com/Henriqueprodr/homebrew-tap/Casks/openderive.rb
# After each release: set version, and sha256 from the release's SHA256SUMS.txt.
cask "openderive" do
  version "0.1.0"
  sha256 :no_check # replace with the sha256 of OpenDerive-#{version}.zip

  url "https://github.com/Henriqueprodr/OpenDerive/releases/download/v#{version}/OpenDerive-#{version}.zip"
  name "OpenDerive"
  desc "Handwritten maths notes with a tutor that checks each line of working"
  homepage "https://github.com/Henriqueprodr/OpenDerive"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: ">= :big_sur"

  app "OpenDerive.app"

  # Ad-hoc signed, not notarized: strip quarantine so it opens without the Gatekeeper prompt.
  postflight do
    system_command "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "#{appdir}/OpenDerive.app"]
  end

  zap trash: [
    "~/Library/Application Support/OpenDerive",
    "~/Library/Saved Application State/io.github.henriqueprodr.openderive.savedState",
  ]
end
