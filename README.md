# Mini Coding Agent

Minimálny coding agent v Rust-e pre malé LLM modely (do 8k tokenov).

Pripojí sa na Ollama, pošle úlohu, a agent samostatne používa nástroje (read, write, ls, grep) kým úlohu nesplní.

## Inštalácia

```bash
cargo build --release
```

## Použitie

```bash
# Základné použitie (single-shot)
mini-agent "prečítaj main.rs a pridaj komentáre"

# Interaktívny REPL mód (bez argumentu)
mini-agent

# Iný model
mini-agent --model deepseek-coder:1.3b "oprav bug v parser.rs"

# Iný Ollama server
mini-agent --url http://192.168.1.10:11434 "task"

# Alebo cez env premenné
OLLAMA_MODEL=qwen2.5:0.5b mini-agent "vytvor hello world v pythone"
OLLAMA_URL=http://192.168.1.10:11434 mini-agent "task"
```

## Ako to funguje

1. Agent dostane úlohu od používateľa
2. Pošle ju na LLM s minimálnym system promptom (~70 tokenov)
3. LLM odpovie buď tool callom (`<read>file</read>`) alebo finálnou odpoveďou
4. Ak tool call: agent vykoná nástroj, pošle výsledok späť LLM
5. Opakuje sa kým LLM neodpovie bez tool callu (max 20 kôl)

## Nástroje

| Nástroj | Syntax | Popis |
|---------|--------|-------|
| read | `<read>path</read>` | Čítanie súboru |
| write | `<write path="p">obsah</write>` | Zápis do súboru |
| ls | `<ls>dir</ls>` | Listovanie súborov |
| grep | `<grep dir="d">vzor</grep>` | Hľadanie v súboroch |

## Správa kontextu

- System prompt: ~70 tokenov
- Tool výsledky: max 3000 znakov (orezané)
- Konverzácia: max ~24000 znakov (~6000 tokenov), staršie kroky sa automaticky zahadzujú
- Max 20 kôl na úlohu

## Predvolený model

`qwen3.5:4b` — kompaktný, rýchly, dobrý na coding tasks.
