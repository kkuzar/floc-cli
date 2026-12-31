cask "floc" do
  version "0.1.1"

  on_macos do
    sha256 "1f4f700138985d318e8b97de4cb250be0ad9ca06a73e8eaceebc9219e26a64ca"
    url "https://github.com/kkuzar/floc-cli/releases/download/v#{version}/floc-v#{version}-macos-arm64.tar.gz"
    depends_on arch: :arm64
  end
  on_linux do
    sha256 "e69b019799a91752f80b08445ad983d348ae27c64429b063f479f342cf08fec4"
    url "https://github.com/kkuzar/floc-cli/releases/download/v#{version}/floc-v#{version}-linux-x86_64.tar.gz"
    depends_on arch: :x86_64
  end

  name "Floc"
  desc "Count code, comments and blank lines in Git working trees"
  homepage "https://kkuzar.github.io/floc-cli/"

  binary "floc"

  zap :not_required
end
