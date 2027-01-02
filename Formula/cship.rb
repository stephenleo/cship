# Installs the prebuilt cship binaries from the GitHub release.
# scripts/update-homebrew-formula.sh rewrites the release URLs and sha256 lines;
# the Release workflow runs it and opens a pull request for each release.
class Cship < Formula
  desc "Customizable statusline for Claude Code and Codex, configured in TOML"
  homepage "https://cship.dev"
  license "Apache-2.0"

  livecheck do
    url :stable
    strategy :github_latest
  end

  on_macos do
    on_arm do
      url "https://github.com/stephenleo/cship/releases/download/v3.1.0/cship-aarch64-apple-darwin"
      sha256 "47c70424f50c73ca88888d37c47f771cd5ab0fdf7d88f086e4fe220dc91c5c39"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v3.1.0/cship-x86_64-apple-darwin"
      sha256 "625438df210899b16c049033b14d08cb4f3cb9a128e3ed50a08412cdc7609a32"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/stephenleo/cship/releases/download/v3.1.0/cship-aarch64-unknown-linux-musl"
      sha256 "450cd9f68545fccd6b69e2a15cf73cea5ebe7b861286afe0e22fff0610ac34db"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v3.1.0/cship-x86_64-unknown-linux-musl"
      sha256 "38ea5bee7774313166e051a7af67ea6e062e37872973dd613139d0bc5227774e"
    end
  end

  def install
    # Release assets are bare binaries named cship-<target>.
    bin.install Dir["cship-*"].first => "cship"
  end

  test do
    (testpath/"cship.toml").write <<~TOML
      [cship]
      format = "$cship.model $cship.cost"
    TOML
    input = '{"model":{"display_name":"Opus"},"cost":{"total_cost_usd":1.5}}'
    output = pipe_output("#{bin}/cship --config #{testpath}/cship.toml", input, 0)
    assert_equal "Opus $1.50", output.chomp
    assert_match version.to_s, shell_output("#{bin}/cship --version")
  end
end
