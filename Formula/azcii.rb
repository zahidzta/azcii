class Azcii < Formula
  desc "Terminal camera that renders your webcam feed as live ASCII art"
  homepage "https://zahidzta.github.io/azcii/"
  version "1.0.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/zahidzta/azcii/releases/download/v1.0.0/azcii-aarch64-apple-darwin.tar.xz"
      sha256 "bdb2bb1096d05931149842fc4874dc70caec989d9e083c117b1b27133c52f33c"
    else
      url "https://github.com/zahidzta/azcii/releases/download/v1.0.0/azcii-x86_64-apple-darwin.tar.xz"
      sha256 "0ee3115a6537f0f2dfd8839e2c7840aebae823efe983bc304ab5cffa73c73c8e"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/zahidzta/azcii/releases/download/v1.0.0/azcii-x86_64-unknown-linux-gnu.tar.xz"
      sha256 "600b29a6372658814ae65c15afe5fdea4de32b6b7a263fb23ca1995790943265"
    end
  end

  def install
    bin.install "azcii"
  end

  test do
    assert_predicate bin/"azcii", :executable?
  end
end
