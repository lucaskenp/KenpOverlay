---
status: draft
date: 2026-12-03
implements: [ADR-0002, ADR-0003]
---

# SPEC-0001: Estado do personagem em tempo real (Client.txt)

## Graph Edges

- **Implements:** [ADR-0002](../../../adrs/ADR-0002-conformidade-politica-ggg.md) — só canais permitidos pela GGG
- **Implements:** [ADR-0003](../../../adrs/ADR-0003-fonte-estado-personagem.md) — log + itens copiados + PoB

## Overview

Acompanha o `Client.txt` do PoE2 e mantém o estado atual do personagem: nome, classe, nível, área, nível da área e mortes. É a base da campanha (SPEC-0002) e da avaliação de itens (SPEC-0003). Os padrões de linha de log seguem os que as duas referências já validaram (`Log_Parse` no Exile-UI e `log-watcher.cjs` no Guia do Exilado).

## Requirements

### Requirement: Localização do Client.txt

O sistema MUST localizar o `Client.txt` do PoE2 automaticamente, procurando nas instalações conhecidas (Steam e standalone). O jogador MUST poder escolher outro caminho manualmente. O caminho escolhido SHALL ser persistido.

#### Scenario: Instalação Steam padrão

- **WHEN** o arquivo existe em `...\steamapps\common\Path of Exile 2\logs\Client.txt`
- **THEN** o sistema passa a usá-lo sem nenhuma ação do jogador

#### Scenario: Arquivo não encontrado

- **WHEN** nenhum caminho conhecido existe
- **THEN** o overlay mostra um aviso com um botão para escolher o arquivo, e as demais funções continuam funcionando

### Requirement: Leitura incremental do Client.txt

O sistema MUST ler apenas os bytes novos do arquivo, com intervalo de verificação de no máximo 500 ms. Na abertura, MUST fazer uma varredura reversa de até 3 MB para recuperar o estado atual, sem disparar notificações para eventos antigos. Se o arquivo for truncado ou trocado, MUST recomeçar do início sem travar. A leitura MUST NOT bloquear a thread da interface.

#### Scenario: Linha nova de área

- **WHEN** o jogo grava `Generating level 12 area "G1_4" with seed 123`
- **THEN** em até 500 ms o estado passa a ter `area_id = "g1_4"` e `area_level = 12`, e é emitido um evento `AreaChanged`

#### Scenario: App aberto no meio da sessão

- **WHEN** o app inicia e o log já tem horas de jogo
- **THEN** o estado reflete a última área e o último nível encontrados na varredura, com `initial = true`, e nenhum alerta é exibido

#### Scenario: Log rotacionado

- **WHEN** o tamanho do arquivo diminui entre duas leituras
- **THEN** o leitor recomeça do byte 0 e continua emitindo eventos normalmente

### Requirement: Eventos reconhecidos

O parser MUST reconhecer pelo menos estes eventos:
- troca de área (ID, nível, seed);
- level up (personagem, classe, nível);
- morte;
- login ou abertura do log.

Os IDs de área MUST ser normalizados para minúsculas, removendo o prefixo `c_` antes de `g`/`p` + dígito. IDs com bug conhecido MUST ser corrigidos com uma tabela de correções: `c_g2_9_2_` → `c_g2_9_2` e `c_g3_16_` → `c_g3_16`. Linhas não reconhecidas MUST ser ignoradas sem erro.

#### Scenario: Level up

- **WHEN** a linha contém `: Fulano (Monk) is now level 23`
- **THEN** é emitido `LevelUp { character: "Fulano", class: "Monk", level: 23 }`

#### Scenario: Linha irrelevante

- **WHEN** a linha é uma mensagem qualquer de chat ou de rede
- **THEN** nenhum evento é emitido e não há log de erro

### Requirement: Múltiplos personagens

O estado MUST ser separado por nome de personagem. Progresso de campanha, snapshot de equipamento e build MUST pertencer ao personagem ativo, que é o último a aparecer em um evento de nível ou login.

#### Scenario: Troca de personagem

- **WHEN** um level up chega com outro nome de personagem
- **THEN** o personagem ativo muda, e o progresso e o equipamento exibidos passam a ser os dele

### Requirement: Parser puro e testável

O parser de linhas MUST ser uma função pura (`&str → Option<LogEvent>`) em `crates/core`, coberta por:
- testes com fixtures reais;
- property tests (nunca entra em pânico com qualquer entrada UTF-8 ou bytes inválidos).

#### Scenario: Entrada aleatória

- **WHEN** o parser recebe strings arbitrárias geradas pelo proptest
- **THEN** ele nunca entra em pânico
