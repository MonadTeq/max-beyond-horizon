# max_ai_llm — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_ai_llm` library).

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/client/chat.rs` | `crate::client::chat` | The `ChatClient` call loop: budgets, retries and reply classification. |
| `src/client/parse.rs` | `crate::client::parse` | Parsing an OpenAI-compatible completion: tool calls, usage and error bodies. |
| `src/client.rs` | `crate::client` | OpenAI-compatible `chat/completions` client with retries and budgets (§5.3). |
| `src/config.rs` | `crate::config` | Per-slot LLM configuration: providers, budgets, modes and prompt settings. |
| `src/driver/host.rs` | `crate::driver::host` | The `PlayerDriver` host contract: configure, phases, poll, report and shutdown. |
| `src/driver/manifest.rs` | `crate::driver::manifest` | The driver manifest and the stable driver ids of a model/slot. |
| `src/driver/setup.rs` | `crate::driver::setup` | Driver construction, accessors and the slot settings. |
| `src/driver/turns.rs` | `crate::driver::turns` | Turn jobs, prompt compilation, outcomes and the host-poll deadline. |
| `src/driver/worker.rs` | `crate::driver::worker` | The worker thread: one synchronous HTTP round trip per job. |
| `src/driver.rs` | `crate::driver` | `LlmDriver` — the `PlayerDriver` of the LLM path (§4.1, §4.3, §5). |
| `src/http.rs` | `crate::http` | The HTTP transport seam: one POST, one response, no async runtime. |
| `src/hybrid.rs` | `crate::hybrid` | The hybrid of §5.4: the LLM strategy and the deterministic micro script. |
| `src/lib.rs` | `crate` | `max_ai_llm` — the LLM player driver of M.A.X. BRH. |
| `src/prompt/compaction.rs` | `crate::prompt::compaction` | The compaction ladder: the budget loop of `compact` and its trim steps. |
| `src/prompt/events.rs` | `crate::prompt::events` | Event journal lines and the prompt-injection guard of the texture. |
| `src/prompt/render.rs` | `crate::prompt::render` | Section renderers of the compact texture: header, map, units, economy, research, events. |
| `src/prompt.rs` | `crate::prompt` | The prompt compactor: `PlayerView` + event journal → a compact text texture (§5.1). |
| `src/replay.rs` | `crate::replay` | The command log: a match recorded with an LLM plays back without the LLM (N2). |
| `src/reply/command.rs` | `crate::reply::command` | Building a `Command` from a validated intent through the shared order constructors. |
| `src/reply/fields.rs` | `crate::reply::fields` | Field parsers and observation lookups of the reply validator. |
| `src/reply/resolve.rs` | `crate::reply::resolve` | Resolution of one reply: the call loop and the per-tool semantic checks. |
| `src/reply.rs` | `crate::reply` | Reply → `Command`: schema validation, semantic checks and payload assembly (§5.2). |
| `src/tools.rs` | `crate::tools` | The tool schema of the adapter: tool specs, names and prompt lines. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/client_tests.rs`, `src/config_tests.rs`, `src/driver_tests.rs`,
`src/http_tests.rs`, `src/hybrid_tests.rs`, `src/prompt_tests.rs`,
`src/replay_tests.rs`, `src/reply_tests.rs`, `src/tools_tests.rs`.
