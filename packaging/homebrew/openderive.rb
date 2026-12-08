# Lives in github.com/Henriqueprodr/homebrew-tap/Casks/openderive.rb (this is a copy).
# After each release: update version and sha256 there.
cask "openderive" do
  version "0.1.0"
  sha256 "459ab2b77142b6f0c83bbdc0ee44c42f8a42f5304c68b17233e36e8721bb3f99" # from the release's SHA256SUMS.txt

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
