# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build & Run

```bash
cargo build --release        # optimized binary at target/release/mini-agent
cargo build                  # dev build
cargo run                    # REPL mode
cargo run -- "task"          # single-shot mode
```

No tests or linter configured.

## Architecture

Single-file Rust project (`src/main.rs`, ~400 lines) — a minimal coding agent for small LLMs (8k context). Built to test Qwen 3.5 4B on Mac M3 8GB where full-featured agents (Kilocode, OpenCode) overwhelm the model's context window and RAM.

**Flow:** user task → system prompt + task → Ollama chat API → parse XML tool calls → execute tool → send result back → repeat (max 20 turns) → final text response.

**Key components in main.rs:**
- **System prompt** (~40 tokens) — kept minimal for small models, every token counts
- **Tool parsing** (`parse_tag`, `parse_tool`) — tolerant XML parser that handles malformed tags (missing closing tags, wrong attribute names) from small models
- **Tool execution** (`exec_tool`) — runs tools with path sandboxing via `safe_path()`
- **Context management** (`trim_context`) — trims oldest turns to stay under 24k chars (~6k tokens)
- **Spinner** — background thread shows `⠋ thinking...` during Ollama calls
- **Agent loop** (`run_task`) — orchestrates turns, context clears after each task
- **REPL** — interactive mode with `/model` (switch model via Ollama API) and `/quit`

**Sandboxing:** Agent `chdir`s into `workspace/` at startup. `safe_path()` canonicalizes paths and rejects anything outside cwd.

## Conventions

- Documentation, UI strings, and README are in Slovak
- System prompt must stay minimal — small models can't handle verbose instructions
- Parser must be tolerant — small models produce malformed XML regularly
- Dependencies are intentionally few (ureq, serde, serde_json)
- Release profile optimizes for binary size (opt-level="s", LTO, strip)
- `workspace/` contains test output and is committed to git as testing evidence
