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
      url "https://github.com/stephenleo/cship/releases/download/v2.2.0/cship-aarch64-apple-darwin"
      sha256 "895c7f1f739f503805e781f58fe8156c4af45dab4dc634284419225c9dcc0161"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v2.2.0/cship-x86_64-apple-darwin"
      sha256 "f39c6d8d80567715746cfddcee69ebfbbdca70506c2b8e911e1855ac6e2efe64"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/stephenleo/cship/releases/download/v2.2.0/cship-aarch64-unknown-linux-musl"
      sha256 "58879459085d0c72180b98fb440a938a67567db5c931fe31100360608d647c9f"
    end
    on_intel do
      url "https://github.com/stephenleo/cship/releases/download/v2.2.0/cship-x86_64-unknown-linux-musl"
      sha256 "b188b01fe9a496feb55f2dd7a2115621749998f7a2cf0cdce7594f49f32ff8a7"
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
