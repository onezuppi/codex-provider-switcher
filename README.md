# Codex Provider Switcher

[Русская версия](README.ru.md)

A Windows tray app that switches Codex between ChatGPT sign-in (OpenAI) and a LiteLLM gateway. It waits for active chats to finish, asks before closing Codex, and starts it again after verifying the configuration change.

![Windows tray panel with sample limit values](docs/windows-tray.png)

## Install and use on Windows

1. Download `CodexProviderSwitcher.exe` from [Releases](../../releases) or the Windows artifact from [Actions](../../actions). Extract the artifact ZIP if needed.
2. On Windows 10 or 11 x64, install Codex from the Microsoft Store and run the switcher. No .NET runtime is required. The switcher finds the installed package and uses `CODEX_HOME` or `%USERPROFILE%\.codex`.
3. Left-click the tray icon to open the panel. Click a provider tile once to view its limits or twice to switch. Use Space to view and Enter to switch with the keyboard. Right-click for details, model refresh and startup settings. Esc closes the panel.

The panel shows reported ChatGPT limit windows and reset times, or LiteLLM budgets. The detailed LiteLLM view shows key, team and member budgets, RPM and TPM when supplied by the gateway. The selected view refreshes every 10 minutes. Windows picks the app language; English and Russian are included.

## Configure LiteLLM

Set `LITELLM_BASE_URL` and `LITELLM_API_KEY` in Windows user environment variables. Use your gateway's HTTPS URL, with or without `/v1`. In the Codex `config.toml`, register the provider:

```toml
[model_providers.litellm]
name = "LiteLLM"
base_url = "https://gateway.example.com/v1"
env_key = "LITELLM_API_KEY"
wire_api = "responses"
```

Replace the example URL. The switcher updates the endpoint from the environment and never writes the key value to the config. On activation it downloads and validates the model catalog. Use **Refresh models** in the tray menu after gateway changes. Image support comes from gateway metadata, with a compatibility rule for Gemma 4. To opt specific compatible aliases into the extended reasoning menu, set `LITELLM_REASONING_MODELS` to a comma-separated list of model IDs. Switching back to OpenAI restores its prior model and catalog settings.

### Fast processing

The **Show Fast models** tray option is off by default. It includes existing LiteLLM aliases ending in `-fast`, such as `sol-fast`, immediately after `sol` when both are available. Configure priority processing for those aliases on the gateway. Changing the setting while LiteLLM is active starts a catalog refresh and asks before restarting Codex. If you cancel, use **Refresh models** later to apply the saved setting.

Use **Refresh models** in the tray menu to import advertised Fast tiers. Codex Desktop may hide its speed control for custom providers even when the catalog includes Fast. For a model that advertises Fast, launch the CLI with `codex -m <model-id> -c 'service_tier="fast"'` while LiteLLM is active. This sets the preferred tier for that CLI launch. Check the response `service_tier` to confirm priority processing.

## Build and diagnostics

Windows requires Rust with the MSVC target, MSVC Build Tools and the Windows SDK. Run from the repository root:

```powershell
pwsh -NoProfile -File scripts/build-windows.ps1
```

The output is `windows-rust/target/release/codex-provider-switcher.exe`. CLI options: `--show` opens the panel; `--openai` and `--litellm` request a switch. `--check report.txt` checks configuration, chat activity, quotas and catalog without switching providers. Keep the diagnostic report local if it contains account data.

GitHub Actions checks and builds Windows x64. The executable is attached to each run; pushing a `v*` tag publishes it to a GitHub Release.
