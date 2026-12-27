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
      url "https://github.com/stephenleo/cship/releases/download/v3.0.0/cship-aarch64-apple-darwin"
      sha256 "7efebec103627f74fb40d561d1bb7bda8d40d2b2ead879bd1f01ebd1f23df9ce"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v3.0.0/cship-x86_64-apple-darwin"
      sha256 "45af45af2164b4ec1333b312058de85c825d4811a09fa696b9d22efb1f984e63"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/stephenleo/cship/releases/download/v3.0.0/cship-aarch64-unknown-linux-musl"
      sha256 "7b06d77f3ce16d9d669d0135d897e450a8d6bcb88e24a0613ba61d92b3729ec2"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v3.0.0/cship-x86_64-unknown-linux-musl"
      sha256 "e9240e3d787cc50bfb4db5b83e088b19882c9d56471f24e81fbc812b12eaa0f6"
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
