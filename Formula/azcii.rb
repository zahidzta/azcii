class Azcii < Formula
  desc "Terminal camera that renders your webcam feed as live ASCII art"
  homepage "https://zahidzta.github.io/azcii/"
  version "0.1.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/zahidzta/azcii/releases/download/v0.1.0/azcii-aarch64-apple-darwin.tar.xz"
      sha256 "845453988553da4c97586059dcd0a4c5971609022fb4b3300dbfc53f05a4421d"
    else
      url "https://github.com/zahidzta/azcii/releases/download/v0.1.0/azcii-x86_64-apple-darwin.tar.xz"
      sha256 "fcfdccea543bf3ae66a54bb45f1e072ca35556b225c7155083976c222d0face9"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/zahidzta/azcii/releases/download/v0.1.0/azcii-x86_64-unknown-linux-gnu.tar.xz"
      sha256 "f2e38cfcb24236db23edca09964ef84439a4b328407d98256e3094e34880739e"
    end
  end

  def install
    bin.install "azcii"
  end

  test do
    assert_predicate bin/"azcii", :executable?
  end
end
