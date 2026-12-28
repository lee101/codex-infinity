# Codex Infinity tools

Sign in at <https://codex-infinity.com/account> and copy your account API key.
Set `CODEX_INFINITY_API_KEY` in the environment where you run Codex. Avoid putting
credentials in shell history, prompts, or repository files.

```sh
codex infinity connect
codex infinity status
```

`connect` shows sign-in instructions when the key is missing. When it is present,
both commands verify account authentication and report the effective MCP setting.
They do not launch paid tasks or change your browser login. Status does not perform
an MCP handshake; the next agent session initializes the server and lists tools.

Codex automatically adds the `codex-infinity` MCP server at
`https://codex-infinity.com/api/mcp` when this environment variable is nonempty.
The configuration contains an environment reference, never the secret itself.
Explicit settings for this server or the legacy `codex_infinity` alias take precedence, including tool restrictions;
organization MCP requirements still apply. The server is optional, so an outage
does not prevent `codex exec` from starting.

To disable automatic tools, add this to `config.toml`:

```toml
[mcp_servers.codex-infinity]
url = "https://codex-infinity.com/api/mcp"
bearer_token_env_var = "CODEX_INFINITY_API_KEY"
enabled = false
```

The server provides the site's tools catalog, cloud tasks and models, image tools,
and library skills via `read_skill`. Availability depends on the deployed server
and account. Skills can be read by the agent through MCP; they are not installed
or executed automatically on the local machine. Paid operations use your account's
billing and the agent's configured approval policy.

## Sync selected provider keys

Key upload is explicit and only reads the selected environment variables:

```sh
codex infinity sync-keys --provider openai --provider openrouter
```

| Provider | Local environment variable |
| --- | --- |
| `openai` | `OPENAI_API_KEY` |
| `anthropic` | `ANTHROPIC_API_KEY` |
| `google` | `GOOGLE_AI_KEY` (`GOOGLE_API_KEY` fallback) |
| `deepseek` | `DEEPSEEK_API_KEY` |
| `zai` | `ZAI_API_KEY` |
| `openrouter` | `OPENROUTER_API_KEY` |
| `netwrck` | `NETWRCK_API_KEY` |
| `fal` | `FAL_API_KEY` (`FAL_KEY` fallback) |
| `openpaths` | `OPENPATHS_API_KEY` |
| `cursor` | `CURSOR_API_KEY` |

All selected variables must be nonempty before any request is sent. The upload
updates those provider keys in your Infinity account and preserves other keys.
Repeated provider selections are deduplicated. It does not scan credential files,
upload Codex/Claude OAuth sessions, or download cloud secrets. The website returns
masked keys, and the CLI never prints keys or response bodies. Requests do not
follow redirects when authenticating or uploading keys.

## Chat Completions providers

The agent's Chat Completions adapter supports namespaced function tools and wraps
freeform tools such as code execution and patching in an `input` string parameter.
It restores their original identity and input after streaming, and preserves calls
and outputs in conversation history. Local routing metadata is removed before the
HTTP request. Responses-only web search and tool search are omitted; use available
MCP tools for provider-independent functionality. Colliding flattened names fail
explicitly instead of routing to the wrong tool.

Rust callers constructing raw `ChatRequest` values should use `ChatRequest::new(body,
headers)`; requests now retain private tool-routing metadata. `ChatRequestBuilder`
configures that metadata automatically for adapted Codex tools.

## Background app server

The TUI runs its app server inside the `codex-infinity` process by default
(`daemon_auto_start` is off). The managed daemon is installed and updated by
upstream's installer, so it runs stock Codex: newer models can be missing and the
Infinity prompts are lost. A daemon that is already running is reused only when its
version matches this build.

Enabling `features.daemon_auto_start`, or running `codex-infinity agents`, which
always needs the daemon, brings back upstream's managed server.

## GPT-6.1 Sol and concise prompts

Select the model with `codex -m gpt-6.1-sol`, or set `model = "gpt-6.1-sol"`
in your Codex `config.toml`. The bundled catalog includes the concise Infinity
prompt for GPT-6.1 Sol and keeps the model's code-mode tool settings.
Switches within one provider preserve its active endpoint and headers. Gateway
model slugs select their provider unless a provider is explicitly pinned.

Every model listed in the picker ships with the concise Infinity base prompt.
Catalog refreshes preserve it while retaining refreshed tool, approval, and
collaboration messages. A top-level `model_instructions_file`
can override the base prompt with your own instructions.

Production releases use an Infinity version suffix, for example
`0.180.0-infinity.1`, with the current upstream release version. The numeric
version is sent to model discovery; retaining an old fork version can hide
models that are available in the current upstream client. Raise it as part of every
upstream merge, to at least the highest `minimal_client_version` in the bundled catalog.

Keep the upstream `codex` executable and the fork `codex-infinity` executable
separate. Install the fork as a complete release package and point shell
shortcuts at its published package, rather than a stale build-tree binary.
Sol low selects `gpt-6.1-sol` with `model_reasoning_effort = "low"`.

Build and deploy both `codex` and `codex-code-mode-host` from the same commit:

```sh
just assemble-codex-package --target x86_64-unknown-linux-gnu \
  --cargo-profile release --package-dir /tmp/codex-infinity-package
```

The package builder verifies and downloads the pinned Codex V8 artifacts for
the code-mode host. Keep the executables together so Codex can find the host.
Updating the installed binaries takes effect for newly started sessions.

On Linux or macOS, assemble into a fresh directory under
`~/.local/share/codex-infinity/releases`, then activate the complete trusted
package from the corresponding source checkout. For example, after building
the package above on Linux, run

```sh
release="$HOME/.local/share/codex-infinity/releases/$(git rev-parse HEAD)"
mkdir -p "$(dirname "$release")"
test ! -e "$release" && mv /tmp/codex-infinity-package "$release" &&
  python3 scripts/activate_infinity.py "$release"
```

For unattended agents use `--require-sandbox` before the release path.
This also runs a local echo command through the candidate's native sandbox
in a temporary Codex home. An unsuccessful probe stops activation before
any launcher changes. It tests startup, not the complete security policy.

Activation checks the manifest, helpers and executable version, then
switches the managed launchers to the same `current` link. A failed
post-install version check restores the old links. Configure scheduled jobs
to call `$HOME/.local/bin/codex-infinity` so they follow the same release.
Check `--version` through the actual job launcher when diagnosing an Astra
upgrade error. An explicit override or an older build-tree binary may
still select a different version.

Empty background polls default to 30 seconds to reduce model turns. Explicit
short waits remain available, with a five-second minimum; stdin writes default
to 250 milliseconds. Setting a provider's `stream_max_retries = 0` disables
automatic sampling retries and waits for usage resets. Model capacity
overloads are still waited out, so a long capacity outage never ends a turn.
