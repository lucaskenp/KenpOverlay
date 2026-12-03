---
status: draft
date: 2026-12-03
implements: [ADR-0008, ADR-0005, ADR-0006]
---

# SPEC-0006: Releases e atualização do app

## Graph Edges

- **Implements:** [ADR-0008](../../../adrs/ADR-0008-releases-e-atualizacao.md) — releases, aviso e atualização assinada
- **Implements:** [ADR-0005](../../../adrs/ADR-0005-consulta-trade-e-precos.md) — módulo de rede único, hosts fechados
- **Implements:** [ADR-0006](../../../adrs/ADR-0006-build-reprodutivel-e-qualidade.md) — build reprodutível

## Overview

Cada tag `vX.Y.Z` gera uma release no GitHub com o ZIP portátil assinado. O app avisa quando há versão nova e se
atualiza quando o jogador pede.

## Requirements

### Requirement: Release assinada

O workflow de release MUST rodar `fmt`, `clippy` e testes antes do build, MUST falhar se a tag diferir da versão do
`Cargo.toml` e MUST publicar o ZIP, o `SHA256SUMS` e o `SHA256SUMS.minisig`. Sem a chave secreta, MUST falhar.

#### Scenario: Tag errada

- **WHEN** a tag `v0.3.0` é enviada com `version = "0.2.0"` no `Cargo.toml`
- **THEN** o workflow falha e nenhuma release é criada

### Requirement: Aviso de versão nova

Ao iniciar, se a opção "Procurar atualizações ao iniciar" estiver ligada, o app MUST fazer no máximo uma requisição a
`releases/latest`. Se a versão publicada for maior que a do app, o menu e a bandeja MUST mostrar "Nova versão X
disponível". Falha de rede MUST NOT incomodar o jogador: o menu só mostra o erro discretamente.

#### Scenario: Versão igual

- **WHEN** a release mais recente é `v0.1.0` e o app é 0.1.0
- **THEN** nada é mostrado além de "Você está na versão mais recente" no menu

### Requirement: Atualização verificada

A atualização MUST começar só por clique do jogador. O app MUST verificar a assinatura do `SHA256SUMS` com a chave
pública embutida e o SHA-256 do ZIP antes de gravar qualquer arquivo. Entradas do ZIP com caminho absoluto ou `..`
MUST ser rejeitadas. Rodando fora de uma instalação (sem `data/` ao lado do exe), o app MUST NOT se atualizar.

#### Scenario: ZIP adulterado

- **WHEN** o hash do ZIP baixado não confere com o `SHA256SUMS` assinado
- **THEN** nada é gravado e o menu mostra "Download inválido: atualização cancelada"

### Requirement: Rede restrita

Toda requisição MUST passar por `vibe-net`, MUST ir só a hosts da lista do ADR-0008 (incluindo cada redirecionamento)
e MUST NOT enviar dados do jogador.

#### Scenario: Redirecionamento para host desconhecido

- **WHEN** o download redireciona para um host fora da lista
- **THEN** a requisição é abortada com erro
