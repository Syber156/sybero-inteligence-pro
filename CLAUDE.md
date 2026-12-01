# CLAUDE.md — Sybero Inteligence Pro

Leia primeiro `STATE.md`. Consulte `SPEC.md`/`ARCHITECTURE.md`/`DESIGN_SYSTEM.md` só na seção necessária.

## Regras permanentes
- Nome oficial exato: **Sybero Inteligence Pro** (marca centralizada em `shared/brand/brand.json`; nunca duplicar strings de marca — gerar via `scripts/gen_tokens.py`).
- Assinatura nos arquivos principais: `Desenvolvido por Marcelo de Oliveira Lima`.
- Motor em Rust (`core/sybero-core`), independente de UI. UIs chamam apenas a API JSON (`api.rs`) via FFI (`bindings/ffi`).
- Nunca inventar dados Pokémon. Dataset: `data/champions/dataset.json` (gerado por `scripts/import_showdown.cjs`, status `reference_unverified`).
- Nunca apresentar heurística como probabilidade de vitória. Sem estatísticas fictícias em produção; fixtures marcadas `fixture`.
- Conformidade: sem leitura de memória, injeção, automação de comandos, interceptação de rede ou evasão de anticheat.
- Alterações incrementais; não reescrever módulos funcionais; atualizar `STATE.md` ao final de cada etapa.

## Comandos
- Testes motor: `cargo test --workspace`
- Lint/format: `cargo clippy --workspace --all-targets` · `cargo fmt --all`
- Tokens/marca: `python3 scripts/gen_tokens.py`
- Dados: `npm i pokemon-showdown@<ver>` e `node scripts/import_showdown.cjs <node_modules> champions data/champions/dataset.json`
