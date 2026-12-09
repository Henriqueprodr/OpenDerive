# Lives in github.com/Henriqueprodr/homebrew-tap/Casks/openderive.rb (this is a copy).
# After each release: update version and sha256 there.
cask "openderive" do
  version "0.1.1"
  sha256 "d3686a241165463cf2c5ad3338bcdfc4686e7a3794131007042a4c404501724f" # from the release's SHA256SUMS.txt

  url "https://github.com/Henriqueprodr/OpenDerive/releases/download/v#{version}/OpenDerive-#{version}.zip"
  name "OpenDerive"
  desc "Handwritten maths notes with a tutor that checks each line of working"
  homepage "https://github.com/Henriqueprodr/OpenDerive"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on :macos

  app "OpenDerive.app"

  # Ad-hoc signed, not notarized: strip quarantine so it opens without the Gatekeeper prompt.
  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/OpenDerive.app"]
  end

  zap trash: [
    "~/Library/Application Support/OpenDerive",
    "~/Library/Saved Application State/io.github.henriqueprodr.openderive.savedState",
  ]
end
