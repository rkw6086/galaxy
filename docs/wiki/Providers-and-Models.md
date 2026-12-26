# Providers and models

Galaxy connects to the providers you configure. A connection supplies authentication, an endpoint or runtime, and a model catalog. A profile chooses models and controls the agent's actions. These are separate settings: configuring a provider does not authorize every tool or allow every orchestration model.

## Add a connection

On a fresh desktop install, choose **Next** on the Galaxy title screen to open the guide. Choose **Connect a provider**, select a provider, and follow its connection form. You can add another provider immediately after saving. **Skip provider setup** takes you to the terminal lesson. Use **Next** and **Back** to explore split panes, profiles, permissions, and your first chat, then choose **Open workspace**. To replay the intro and guide, choose **Open Galaxy Setup** in the Command Palette.

The soundtrack continues through the lessons and fades out when you open the workspace. Choose **Mute music** or **Play music** in the guide to change it.

Open **Settings → Providers**. The page lists only configured connections. If none are configured, choose **+ Add provider**. The add and edit flows open a modal: choose the provider from the dropdown, enter details or sign in, test the connection, then finish. The modal does not include a Models step. After it closes, the provider panel shows that connection's models. Expand a panel to refresh models, edit, or delete the connection. Each model has its own on/off switch, and **Toggle all** turns every model from that connection on or off together. If only some models are on, the control reads **Some models on**. A configured provider stays enabled; delete it to remove it. Turning every model off is allowed. If the selected or default model is turned off, Galaxy uses another enabled model when one is available, or the no-provider fallback if none remain. Editing ChatGPT, SuperGrok, or Claude Code Subscription shows **Re-connect** so you can sign in again or keep the existing sign-in and test the connection. Older settings names such as **AWS Bedrock**, **OpenAI / LiteLLM**, **Models**, and **Agent runtimes** open this same page. A useful connection name identifies the destination, such as `Work LiteLLM` or `Local server`.

| Connection | What Galaxy needs | Execution ownership |
| --- | --- | --- |
| OpenAI | API key and API base URL; the wizard defaults to `https://api.openai.com/v1` | Galaxy's direct-provider runtime and tools |
| LiteLLM / compatible gateway | The gateway's OpenAI-compatible base URL and any required credential | Galaxy's direct-provider runtime and tools |
| ChatGPT subscription | The in-app ChatGPT authentication flow | Galaxy's native subscription transport and tools |
| xAI SuperGrok subscription | xAI device sign-in in the browser, using a short code shown in Galaxy | Galaxy's native SuperGrok subscription transport and tools |
| Claude Code Subscription | Claude subscription sign-in or a setup token | Galaxy's native Messages transport and tools |
| Anthropic API | Anthropic API key | Galaxy's native Messages transport and tools |
| Google Gemini | A Gemini API key | Galaxy's native Gemini runtime and tools |
| Google Vertex AI | A Google Cloud project, location, and Application Default Credentials | Galaxy's native Vertex AI runtime and tools |
| AWS Bedrock | Configured AWS authentication, region, and available model/profile inventory | Galaxy's native Bedrock runtime and tools |
| ACP agent runtime | A supported external coding-agent connection | The external agent owns its session, model, login, and tool loop |

### OpenAI-compatible gateways and local servers

Use the base URL expected by your server, including its API prefix. A server exposing `/v1/models` commonly uses a base URL ending in `/v1`. Avoid appending `/chat/completions` as the connection base URL.

Use a unique connection name and keep a model attached to the correct connection. Galaxy routes models from `ai.providers` to their owning endpoint rather than choosing an endpoint only from the model's display name.

LiteLLM discovery can combine `/models` with `/model/info` metadata. Other compatible servers may expose only a model list; capabilities and token limits may require review. A successful connection test or discovery is not proof that every listed model can execute tools, accept images, or handle the same request profile.

### AWS Bedrock

Choose the intended AWS authentication method and profile, then check the region. The connection form supports the region from the AWS profile or an explicit override. Credentials must have access to the requested Bedrock models and, where used, inference profiles in that configuration.

Discovery reads the live AWS model and inference-profile inventory. The bundled model catalog enriches metadata; it is not an authorization allowlist. An inventory result, a cached model name, and authorization to invoke a model are different things.

Use the connection's explicit **Test** when you need a fresh discovery/access check. Model toggles and ordinary preference saves are not intended to rescan the entire AWS inventory. If access fails, check the actual AWS account/profile, region, model entitlement/agreement, and error returned for that invocation. Repeatedly toggling unrelated models is not a substitute for fixing access.

### Claude subscription and ACP

Claude Code Subscription is separate from an Anthropic API key. Do not confuse either one with Claude Code's own ACP sign-in flow.

For the separate **Claude Code ACP** connection, explicit setup/test may install pinned official Claude Code and ACP adapter packages into Galaxy's private per-user data directory. Normal agent launches do not download dependencies. Claude Code owns its browser sign-in, credential storage, and refresh; Galaxy does not read Claude Code's credential store.

For direct Anthropic API use, Galaxy owns the request and tool lifecycle. For ACP, Galaxy can display the messages it exchanges with the agent, but cannot expose that agent's internal model requests or compaction.

## Choose models in a profile

Select the active profile and review its base model and any configured terminal-use, coding, or computer-use model roles. Review its allowed orchestration providers as well. A role-specific model can use a different context budget from the base model.

An explicit provider selection restricts orchestration to those configured provider names. An explicitly empty selection permits no providers. Older/unrestricted profiles may include all configured providers. If an agent selects an unexpected destination, check the active profile and connection name first, not only the visible base-model picker.

See [Profiles, permissions, and tools](https://github.com/rkw6086/galaxy/wiki/Profiles-Permissions-and-Tools) for action authorization and MCP access.

## Understand context and reply limits

These values are not interchangeable:

- **Maximum context:** the provider's largest advertised window.
- **Default/efficient input budget:** the smaller positive limit Galaxy uses for ordinary requests, together with any profile cap.
- **Reply/output limit:** the space reserved for the model's next response.
- **Fixed request cost:** system prompts, tools, and other request overhead.
- **Conversation history:** the remaining content that can fit after those reservations.

Galaxy preserves a lower positive default/input/context limit when merging discovery metadata. A larger advertised maximum does not automatically opt the session into an extended context variant. Profile limits and the configured effective-context percentage also affect the usable window.

Compaction can begin before a display reaches the provider's advertised maximum. It reserves room for output and may prepare history for a smaller terminal-use profile. This is different from losing messages without accounting: inspect the activity capture when investigating a specific turn.

If a gateway advertises an output limit as large as its entire context window, report the exact discovered limits and provider/model identity. A maximum context value should not be copied into an output setting merely because both fields contain token counts.

## Advanced settings

Prefer the setup UI for credentials and model discovery. Galaxy also retains settings for legacy single-endpoint configuration (`ai.openai.*`) and multiple named connections (`ai.providers`). Treat the settings file as sensitive: provider entries may contain credentials.

A configuration shape without credentials looks like:

```toml
[ai.openai]
enabled = true

[[ai.providers]]
name = "My compatible gateway"
kind = "litellm"
base_url = "https://gateway.example/v1"

[[ai.providers.models]]
model_id = "your-server-model-id"
display_name = "My model"
context_size = 128000
default_context_size = 128000
```

The endpoint, model ID, and limits are placeholders. Use values supplied by your server, and enter any required credential using the provider UI. Do not paste this example over an existing configuration without preserving its other connections.

## Implementation references

- [Provider setup choices and connection workflow](https://github.com/rkw6086/galaxy/blob/master/app/src/settings_view/provider_setup_view.rs)
- [Provider settings and model configuration types](https://github.com/rkw6086/galaxy/blob/master/app/src/settings/ai.rs)
- [Model preferences and routing](https://github.com/rkw6086/galaxy/blob/master/app/src/ai/llms.rs)
- [Bedrock discovery](https://github.com/rkw6086/galaxy/blob/master/app/src/ai/provider/discovery.rs)
- [Direct Claude subscription warning and credential references](https://github.com/rkw6086/galaxy/blob/master/app/src/ai/claude_subscription.rs)
- [ACP setup](https://github.com/rkw6086/galaxy/blob/master/app/src/ai/acp/setup.rs)
