---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
---

# ADR-0006: Workspace Cargo com núcleo puro testável e build reprodutível

## Context and Problem Statement

O objetivo é um software reprodutível e sem bugs. Lógica misturada com janela e sistema operacional é difícil de testar sem o jogo aberto. Como organizar o código e o build para que cada regra seja testável de forma determinística?

## Decision

* **Workspace Cargo**, com a lógica separada do I/O:
  * `crates/core`: tipos e regras puras (parse de log, parse de item, comparação, motor do guia). Sem I/O, sem relógio do sistema; o tempo é injetado.
  * `crates/data`: carrega e valida `data/*.json` (serde, com schema checado em teste).
  * `crates/net`: rede (ADR-0005).
  * `crates/platform`: Windows (foco de janela, atalhos, área de transferência, envio de tecla) através do crate `windows`, atrás de um trait para permitir um fake em teste.
  * `crates/app`: UI egui (ADR-0001). Só lê o estado e emite comandos.
* **Reprodutível**:
  * `rust-toolchain.toml` com versão fixa;
  * `Cargo.lock` versionado;
  * `cargo build --locked`;
  * perfil `release` com `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`.
* **Portões de qualidade** (local e CI):
  * `cargo fmt --check`;
  * `cargo clippy --all-targets -- -D warnings` (com `clippy::pedantic` em `core`);
  * `cargo nextest run`;
  * `cargo deny check` (licenças e vulnerabilidades).
* **Testes sem o jogo**:
  * fixtures de `Client.txt` e de itens copiados em `tests/fixtures/`;
  * snapshot com `insta`;
  * fuzz/property test (`proptest`) nos parsers.
* **Desempenho**: `criterion` nos parsers e na comparação; instrumentação com `tracing` + Tracy (feature `profiling`).

## Alternative

Um único crate com tudo junto: menos arquivos no início, mas a lógica fica acoplada ao Windows e não dá para testar sem o jogo aberto. Descartado.

## Consequences

* Good, because toda regra de negócio fica testável em segundos, em qualquer máquina
* Good, because o build de hoje e o de daqui a um ano produzem o mesmo resultado
* Bad, because há mais crates e mais fronteiras para manter
