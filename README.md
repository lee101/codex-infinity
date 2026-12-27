<p align="center">
  <img src="./.github/codex-infinity-200h.webp" alt="Codex Infinity" height="200" />
</p>
<h1 align="center">Codex Infinity</h1>

<p align="center"><code>curl -fsSL https://codexinfinitystatic.codex-infinity.com/cli/latest/install.sh | bash</code></p>

<p align="center"><strong>Codex Infinity</strong> is a coding agent for long-running tasks.</p>

<p align="center">Based on <a href="https://github.com/openai/codex">OpenAI Codex CLI</a> with autonomous workflow extensions.</p>

---

## What makes Codex Infinity different?

Three arguments turn Codex into a fully autonomous coding agent:

- **`--auto-next-steps`** -- After each response, automatically continues with the next logical steps (including testing)
- **`--auto-next-idea`** -- Generates and implements new improvement ideas for your codebase
- **`--auto-next-goal`** -- When a `/goal` completes, generates and starts the next goal automatically

```shell
# Autonomous coding -- completes tasks then moves to the next one
codex-infinity --auto-next-steps "fix all lint errors and add tests"

# Finish current steps, then look for further improvements
codex-infinity --auto-next-steps --auto-next-idea

# Goal loop -- finish a goal, then automatically create the next one
codex-infinity --auto-next-goal "/goal improve startup parity with installed Codex"

# Full auto mode with autonomous continuation
codex-infinity --full-auto --auto-next-steps
```

### How automatic continuation handles stalls

With both flags enabled, Codex starts in steps mode. When the completion marker appears, it runs a final review and switches to ideas. Follow-ups rotate through search strategies and use the initial request and recent evidence to choose a checkable next action.

Idea mode asks for up to four distinct options with evidence, stable IDs, first actions and completion checks. It ranks them by impact, confidence, effort and reversibility. The next turn works through the list. A review sends open priorities back for execution. A review ending in `[priorities-verified]` opens another round. Ending a reply with `[auto-next-stop]` stops automatic steps and ideas. With both flags enabled, a steps reply ending in `[priorities-verified]` switches to final verification and then idea mode. These markers control scheduling only and cannot authorize work.

Set `CODEX_INFINITY_LOCAL_NEXT=1` to use local ranking prompts and, with both flags enabled, local step prompts. This skips the additional follow-up model request. The main agent still uses its conversation and tools for evidence. The environment option leaves persisted goal generation unchanged.

Idea mode rotates eight discovery strategies, six execution strategies and four review strategies. A generated contextual lead is optional. After 30 seconds steps and ideas fall back to their local prompts. Three idle turns, consecutive matching outcomes or a third matching outcome within nine turns trigger recovery. A third identical sequence of successful commands and outputs in nine turns also triggers recovery, even if the summary changes. A successful edit or other non-command action resets command history. Only hashes of command sequences are held in memory by this check. A normal ranking turn may use prior evidence without a tool. Recovery moves through reproduction, competing explanations, a different approach and independent remaining work. Each stage has three variants. A fresh outcome backed by successful tool activity resets recovery. Four unsuccessful attempts stop idea mode. The separate steps mode retains its two attempts and existing review cadence.

This is a heuristic. Text-only work can trigger recovery, and changing summaries with tool activity can escape detection. The history resets when the widget is recreated. The separate goal loop is outside this guard.

## Quickstart

Install the latest Linux x86_64 release directly from [codex-infinity.com](https://codex-infinity.com) (recommended — we distribute via the installer and source builds rather than `npm install`):

```shell
curl -fsSL https://codexinfinitystatic.codex-infinity.com/cli/latest/install.sh | bash
```

Or build a complete package from source:

```shell
just assemble-codex-package --target x86_64-unknown-linux-gnu \
  --cargo-profile release --package-dir /tmp/codex-infinity-package
```

Then run `codex-infinity` to get started.

By default, `codex-infinity` runs on `gpt-6.3-astra`. Override it with `-m/--model`, `-c model=...`, or your `~/.codex/config.toml`.

### Authentication

Run `codex-infinity` and select **Sign in with ChatGPT** to use your Plus, Pro, Team, Edu, or Enterprise plan.

Or use an API key:

```shell
export OPENAI_API_KEY=sk-...
codex-infinity "your prompt"
```

### Model providers (auto-detected)

`codex-infinity` auto-detects which provider to use from the model slug and the API keys present in your environment — no `config.toml` edits required. Export a key and select a matching model with `-m`:

| Provider | Env var | Example models |
|----------|---------|----------------|
| OpenAI | `OPENAI_API_KEY` | `gpt-5.4`, `o3` |
| Cerebras | `CEREBRAS_API_KEY` | `cerebras/gpt-oss-120b`, `cerebras/zai-glm-4.7` |
| OpenPaths | `OPENPATHS_API_KEY` | `openpaths/auto`, `cerebras/gpt-oss-120b`, `composer-2.5` |
| OpenRouter | `OPENROUTER_API_KEY` | `anthropic/claude-opus-4.6`, `google/gemini-3.5-flash` |
| Google Gemini | `GEMINI_API_KEY` | `google/gemini-3.5-flash` |
| Z.AI (Zhipu) | `ZAI_API_KEY` | `glm-4.7`, `z-ai/glm-5` |
| DeepSeek | `DEEPSEEK_API_KEY` | `deepseek/deepseek-v4-flash` |
| Cursor | `CURSOR_API_KEY` | `cursor/composer-2.5` |
| Local (OSS) | — (`--oss`) | LM Studio / Ollama models |

**Cerebras** runs the fast open-weight coding models (`gpt-oss-120b`, `zai-glm-4.7`). A `cerebras/*` model prefers a direct Cerebras key (`CEREBRAS_API_KEY`, `https://api.cerebras.ai`) and otherwise falls back to **OpenPaths** ([openpaths.io](https://openpaths.io)), a router that also serves the Cerebras-hosted models — so a single `OPENPATHS_API_KEY` is enough to reach them. Override the endpoints with `CEREBRAS_BASE_URL` / `OPENPATHS_BASE_URL` if needed.

```shell
# Direct Cerebras
export CEREBRAS_API_KEY=csk-...
codex-infinity -m cerebras/gpt-oss-120b "refactor this module"

# Or via OpenPaths (also serves Cerebras models)
export OPENPATHS_API_KEY=op-...
codex-infinity -m cerebras/zai-glm-4.7 "explain this bug"
```

## CLI flags

| Flag | Description |
|------|-------------|
| `--auto-next-steps` | Auto-continue with next logical steps after each response |
| `--auto-next-idea` | Auto-brainstorm and implement new improvement ideas |
| `--auto-next-goal` | Auto-generate and start a new `/goal` after the current goal completes |
| `--full-auto` | Alias for `--approve-for-me`: workspace-write sandbox, approvals auto-reviewed |
| `--yolo` | Skip approvals and sandbox (dangerous) |
| `--yolo2` | Like yolo + disable command timeouts |
| `--yolo3` | Like yolo2 + pass full host environment |
| `--yolo4` | Like yolo3 + stream stdout/stderr directly |
| `-m MODEL` | Select model (e.g. `gpt-5.4`, `o3`) |
| `--oss` | Use local model provider (LM Studio / Ollama) |
| `--search` | Enable live web search |
| `-i FILE` | Attach image(s) to initial prompt |
| `--cd DIR` | Set working directory |
| `--profile NAME` | Use config profile from config.toml |

## Examples

```shell
# Fix a bug with full autonomy
codex-infinity --full-auto --auto-next-steps "fix the failing test in auth.test.ts"

# Refactor with idea generation
codex-infinity --auto-next-steps --auto-next-idea "refactor the API layer"

# Keep goal mode running autonomously
codex-infinity --auto-next-goal "/goal improve benchmark coverage"

# Quick one-shot with yolo mode
codex-infinity --yolo "add error handling to all API endpoints"

# Use a specific model
codex-infinity -m gpt-6.3-astra --auto-next-steps "optimize database queries"

# Use local models
codex-infinity --oss -m llama3 "explain this codebase"
```

## Features

- **Autonomous operation** -- `--auto-next-steps` keeps it working without intervention
- **Idea generation** -- `--auto-next-idea` brainstorms and implements improvements
- **Goal chaining** -- `--auto-next-goal` turns completed `/goal` work into the next objective
- **AnyLLM** -- OpenAI, local models via LM Studio/Ollama, bring your own provider
- **Local execution** -- runs entirely on your machine
- **Concise prompts** -- stripped-down system prompts for faster, more focused responses
- **Higher reliability** -- increased retry limits for long-running autonomous sessions

## Development

### Build from source (Rust CLI)

```bash
just assemble-codex-package --target x86_64-unknown-linux-gnu \
  --cargo-profile release --package-dir /tmp/codex-infinity-package
/tmp/codex-infinity-package/bin/codex "your prompt here"
```

### Fast dev builds

The Rust workspace has ~90 crates. Speed up compilation with:

```bash
# One-time setup
sudo apt install -y mold          # fast linker
cargo install sccache             # compile cache

# Add to ~/.cargo/config.toml
cat > ~/.cargo/config.toml << 'EOF'
[build]
jobs = 72
rustc-wrapper = "sccache"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]
EOF

# Add to shell rc
export SCCACHE_DIR=/path/to/fast/disk/sccache
export SCCACHE_CACHE_SIZE=50G
```

Profile bottlenecks with `cargo build --timings` and check cache hits with `sccache --show-stats`.

### Project structure

- `codex-rs/` -- Rust workspace (TUI, core, sandbox, etc.)
- `codex-cli/` -- npm package wrapper
- `sdk/` -- TypeScript SDK

## Docs

- [**Contributing**](./docs/contributing.md)
- [**Installing & building**](./docs/install.md)

Based on [OpenAI Codex CLI](https://github.com/openai/codex). Licensed under [Apache-2.0](LICENSE).
