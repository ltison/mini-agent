# Mini Coding Agent

Minimálny coding agent v Rust-e pre malé LLM modely, vytvorený na testovanie kódovacích schopností modelu **Qwen 3.5 4B** na zariadení s obmedzenou RAM.

## Prečo to vzniklo

Chcel som otestovať, ako zvláda kódovanie model Qwen 3.5 4B cez Ollama. Existujúci agenti ako **Kilocode** alebo **OpenCode** okamžite zahltili kontext window modelu — posielajú príliš veľa systémových inštrukcií, tool popisov a kontextu. Na Mac M3 s 8 GB RAM bol navyše problém s pamäťou — väčší agenti + model sa jednoducho nezmestili.

Preto vznikol tento minimálny agent:
- System prompt má ~40 tokenov (bežní agenti posielajú stovky až tisíce)
- Kontext sa automaticky maže po každej úlohe (self-clear)
- Staré turny sa orezávajú keď konverzácia presiahne ~6000 tokenov
- Celý agent je jeden Rust súbor, binárka pod 1 MB

## Inštalácia

### Ollama

**macOS:**
```bash
brew install ollama
ollama serve                    # spustí server
ollama pull qwen3.5:4b          # stiahne model (~2.5 GB)
```

**Windows:**
- Stiahnuť z [ollama.com](https://ollama.com/download)
- Po inštalácii sa Ollama spustí automaticky ako služba
```powershell
ollama pull qwen3.5:4b
```

**Linux:**
```bash
curl -fsSL https://ollama.com/install.sh | sh
ollama pull qwen3.5:4b
```

### Agent (Rust)

**macOS:**
```bash
# Ak nemáte Rust:
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

cargo build --release
# Binárka: target/release/mini-agent
```

**Windows:**
- Stiahnuť rustup z [rustup.rs](https://rustup.rs/)
```powershell
cargo build --release
```

**Cross-kompilácia** (z macOS pre Linux):
```bash
rustup target add x86_64-unknown-linux-gnu
cargo build --release --target x86_64-unknown-linux-gnu
```

## Použitie

```bash
# Single-shot mód
mini-agent "vytvor HTML stránku o Prahe"

# Interaktívny REPL mód
mini-agent

# Iný model / server
mini-agent --model deepseek-coder:1.3b "task"
mini-agent --url http://192.168.1.10:11434 "task"

# Env premenné
OLLAMA_MODEL=qwen3.5:4b OLLAMA_URL=http://localhost:11434 mini-agent
```

### REPL príkazy

| Príkaz | Popis |
|--------|-------|
| `/model` | Výber modelu z dostupných v Ollama |
| `/quit` | Ukončenie |

## Ako to funguje

1. Agent vytvorí `workspace/` adresár a prepne sa doň
2. Pošle úlohu na LLM s minimálnym system promptom
3. LLM odpovie XML tool callom alebo finálnou odpoveďou
4. Agent vykoná tool, pošle výsledok späť, opakuje (max 20 kôl)
5. Kontext sa po úlohe vymaže — každá úloha začína s čistým štítom

### Nástroje

| Nástroj | Syntax | Popis |
|---------|--------|-------|
| read | `<read>file</read>` | Čítanie súboru |
| write | `<write path="file">obsah</write>` | Zápis do súboru |
| ls | `<ls>dir</ls>` | Listovanie súborov |
| grep | `<grep>vzor</grep>` | Hľadanie v súboroch |

### Bezpečnosť

- Všetky file operácie sú sandbox-ované do `workspace/` cez path validáciu
- LLM nevie o sandbox-e — pracuje s relatívnymi cestami
- Path traversal (`../../etc/passwd`) je blokovaný

## Výsledky testovania — Qwen 3.5 4B

Testované na **Mac M3, 8 GB RAM**, model bežal cez Ollama s ~2 GB VRAM + 1.6 GB RAM, KV cache 1.4 GB.

### Čo model zvládol

Výstup je v adresári `workspace/`:

- **praha.html** — HTML stránka o Prahe. Model ju najprv vytvoril v češtine, potom na požiadanie preložil do angličtiny. Výsledok je kvalitný — responsívny design, CSS gradienty, grid karty s atrakciami. Pri preklade ale prepísal pôvodný súbor, takže česká verzia sa nezachovala.

- **ms.html** — Minesweeper hra. Ambiciózny pokus — kompletná hra s CSS, timer-om, vlajkami, odhalovaním buniek. Kód má bugy (game logic nefunguje správne, `content` prefix na začiatku súboru z chybného write), ale na 4B model je samotný pokus pozoruhodný.

- **rimalab.py** — Prevodník rímskych čísiel. Funkčný kód s interaktívnym REPL, dokumentáciou v slovenčine, a validáciou vstupu. Obsahuje menšiu chybu (`V` chýba v zozname platných znakov), ale celková logika konverzie je správna.

### Problémy a workaroundy

**1. Model nepoužíval write tool**
Model často vypísal obsah súboru priamo do odpovede namiesto použitia `<write>`. Riešenie: sprísniť system prompt — "Never output file contents directly — use `<write>`."

**2. Nesprávna syntax toolov**
Model miešal syntaxe — písal `<read file="x">` namiesto `<read>x</read>`, alebo vynechával closing tagy. Riešenie: robustný parser v Rust-e, ktorý toleruje obe formy aj chýbajúce closing tagy.

**3. Model bol zahltený zložitejšími inštrukciami**
Pôvodný system prompt s pravidlami ("Use ONE tool per message", "After seeing the result, decide next step") zaberal zbytočné tokeny. Riešenie: skrátiť na minimum — model sa aj tak správa podľa príkladov, nie podľa pravidiel.

**4. Veľký rozptyl v čase odpovedí**
Podľa Ollama logov sa časy odpovedí výrazne líšili podľa zložitosti úlohy:
- Jednoduché odpovede (tool call, krátky text): **9–16 sekúnd**
- Stredne zložité (generovanie súboru): **20–50 sekúnd**
- Komplexné (Minesweeper, dlhé HTML): **1–3+ minúty**
- Občasné 500 chyby pri veľmi dlhých generáciách

Pridali sme spinner (`⠋ thinking...`) aby používateľ vedel, že agent pracuje.

**5. Občasné HTTP 500 od Ollamy**
Pri dlhších generáciách (3+ minúty) Ollama niekedy vrátila 500 error — pravdepodobne timeout alebo OOM. Model zaberá 5.7 GiB z 8 GiB systému, takže sa to pohybuje na hrane.

### Na čo je to vhodné

- Generovanie jednoduchých HTML stránok, skriptov, utilít
- Jednoduché úlohy s 1-3 krokmi (vytvor súbor, prečítaj a uprav)
- Rýchle prototypovanie na slabšom hardware
- Offline kódovanie bez API kľúčov

### Na čo to nestačí

- Komplexné multi-file projekty
- Debugging vlastného kódu (model nevidí runtime výstup)
- Úlohy vyžadujúce dlhý kontext (limity 8k okna sú reálne)
- Spoľahlivé dodržiavanie inštrukcií (malý model improvizuje)

### Poznámka k slovenčine

Qwen 3.5 4B je prvý model tejto veľkosti, s ktorým sa dá reálne komunikovať po slovensky. Rozumie zadaniam, generuje kód s komentármi v slovenčine/češtine (občas mieša), a dokáže produkovať zrozumiteľný výstup. Chyby sa dejú — miešanie jazykov, preklepy, občas odpovie anglicky — ale na 4B model je to výrazný pokrok.

## Štruktúra projektu

```
├── src/main.rs      # Celý agent (~400 riadkov)
├── Cargo.toml       # Závislosti: ureq, serde, serde_json
├── workspace/       # Sandbox pre agenta (výstup z testovania)
└── .gitignore
```

## Ollama — systémové nároky (Qwen 3.5 4B Q4_K_M)

Dáta z Ollama 0.17.5 na Apple M3 8 GB RAM:

| Komponent | Zariadenie | Veľkosť |
|-----------|-----------|---------|
| Váhy modelu | GPU (Metal) | 2.0 GiB |
| Váhy modelu | CPU | 1.6 GiB |
| KV cache | GPU (Metal) | 1.4 GiB |
| Compute graph | GPU (Metal) | 441.7 MiB |
| Compute graph | CPU | 260.1 MiB |
| **Celkom** | | **5.7 GiB** |

**Konfigurácia:**
- Architektúra: qwen35, kvantizácia Q4_K_M
- Flash attention: zapnuté
- Vrstvy: 32/33 na GPU, output vrstva na CPU
- KV cache: 4096 tokenov
- Batch size: 512, vlákna: 4

**Časy štartu modelu:** 6.6–12.2 sekúnd (priemer ~8.9s)

**Časy odpovedí (z GIN logov):**

| Typ úlohy | Čas |
|-----------|-----|
| Jednoduchý tool call | 9–16 s |
| Generovanie súboru | 20–50 s |
| Komplexná generácia (Minesweeper) | 1–3+ min |

**Systémové pozorovania:**
- Voľná RAM počas behu: 1.7–3.5 GiB (kolíše)
- GPU pamäť: 4.8 GiB dostupná z 5.3 GiB
- Pri dlhých generáciách (3+ min) občasné HTTP 500 chyby
- Model zaberá 71% celkovej systémovej pamäte — na 8 GB zariadení je to na hrane

## Licencia

MIT
