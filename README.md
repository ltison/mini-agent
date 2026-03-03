# Mini Coding Agent

Minimálny coding agent v Rust-e s 4 nástrojmi: read, write, ls, grep.

## Použitie

```bash
# Čítanie súboru
cargo run -- read src/main.rs

# Zápis do súboru
cargo run -- write test.txt "Hello World"

# Hľadanie v súboroch
cargo run -- grep "fn main"

# Listovanie súborov
cargo run -- ls
cargo run -- ls src
cargo run -- ls "*.rs"
cargo run -- ls src "*.rs"
```

## Nástroje

- **read** - čítanie obsahu súboru
- **write** - zápis do súboru (vytvorí alebo prepíše)
- **ls** - listovanie súborov v priečinku s maskou (podporuje `*.rs`, `*.txt`, atď.)
- **grep** - vyhľadávanie vzoru v súboroch (rekurzívne)
