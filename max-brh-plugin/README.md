# M.A.X. Game Bridge (DeepSeek Harness plugin)

Host-only Harness plugin that serves an **OpenAI-compatible** endpoint on
`http://127.0.0.1:4413` and forwards every `POST /chat/completions` to the
official DeepSeek API using the **Harness account credential** (no API key in
the game config). The upstream reply — `tool_calls`, `reasoning_content`,
`usage` — passes through unchanged, so the game's `max_ai_llm` driver plays
against the same DeepSeek models the Harness itself uses.

## Configuration (cordis.patch.yml)

| Key | Default | Meaning |
|---|---|---|
| `port` | `4413` | local listen port |
| `host` | `127.0.0.1` | bind address (localhost only) |
| `model` | `deepseek-flash` | model override for every forwarded request |
| `apiOrigin` | `https://api.deepseek.com` | upstream API origin the Harness token resolves for |
| `timeoutMs` | `120000` | upstream timeout |
| `maxBodyBytes` | `4 MiB` | request body cap |

## Connecting the game

In `settings.jsonc` add a slot provider whose `base_url` points at the bridge
(any `api_key` value works — the bridge ignores it and uses the Harness
account):

```jsonc
"llm": {
  "default": {
    "provider": {
      "base_url": "http://127.0.0.1:4413/v1",
      "model": "deepseek-flash",
      "api_key": "dsh-bridge",
      "request_timeout_ms": 30000,
      "max_attempts": 2
    },
    "mode": "turn_based"
  },
  "slots": {}
}
```

Then on the Players screen, right-click a Computer slot until the badge shows
the model name. The Harness must be signed in to its DeepSeek account; while
signed out the bridge returns 401 and the game falls back to `BuiltinForTurn`.
