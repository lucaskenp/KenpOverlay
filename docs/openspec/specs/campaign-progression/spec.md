---
status: draft
date: 2026-12-03
implements: [ADR-0004]
requires: [SPEC-0001, SPEC-0005]
---

# SPEC-0002: Progressão da campanha (onde ir, quais missões e recompensas)

## Graph Edges

- **Implements:** [ADR-0004](../../../adrs/ADR-0004-dados-do-jogo-e-guia-autoral.md) — dados gerados e guia autoral
- **Requires:** [SPEC-0001](../character-state/spec.md) — área e nível em tempo real
- **Requires:** [SPEC-0005](../overlay-shell/spec.md) — HUD sobre o jogo

## Overview

Um HUD compacto mostra sempre o **próximo passo** da campanha:
- para qual área ir e como chegar;
- quais missões fazer ali;
- quais recompensas são importantes para a progressão (gemas, pontos de passiva, resistências permanentes, espírito, runas, frascos).

O guia avança sozinho conforme o jogador troca de área.

## Requirements

### Requirement: Modelo do guia

O guia MUST ser um dado, não código: um arquivo por ato ou interlúdio em `guide/act-N.json`. O formato está descrito em `guide/README.md`. Cada passo tem:
- `id` estável;
- uma ou mais áreas-alvo (IDs de `data/areas.json`);
- texto em pt-BR e en;
- recompensas permanentes, declaradas no próprio passo;
- tags (`optional`, `league_start`, `important`).

O código MUST NOT conhecer atos, áreas ou patches. Os arquivos MUST declarar o `patch`, e ele MUST ser igual ao de `data/areas.json`. A ordem dos arquivos na rota vem do campo `order`, que por padrão vale `act × 10`.

Os IDs de passo MUST NOT mudar depois de publicados.

(Revisado em 2026-12-03: as recompensas ficam no passo, e não num `data/quests.json`, porque a única fonte de missões disponível tinha nomes trocados. Os passos aceitam várias áreas porque o jogo usa dois IDs para Arastas e Ngakanu.)

#### Scenario: Validação do guia

- **WHEN** o guia referencia uma área que não existe nos dados, pertence a outro ato sem `allow_other_act`, tem ID duplicado ou foi escrito para outro patch
- **THEN** o teste de validação falha e lista **todos** os problemas, cada um com arquivo e passo, antes de chegar ao jogador

### Requirement: Avanço automático pela área

O motor do guia MUST avançar para o próximo passo quando o `area_id` atual for o alvo do passo seguinte. A busca olha até 8 passos à frente, para tolerar atalhos, o que dá ao jogador uma janela de busca à frente. Uma ação manual do jogador (avançar ou voltar) MUST ter prioridade sobre o avanço automático por 2 s. Voltar à cidade, a um checkpoint ou reaparecer após a morte MUST NOT retroceder o guia. Voltar a uma área de campanha que o guia já passou (até 8 passos atrás) MUST levar o guia de volta ao passo dela, exceto em cidades e hubs (áreas usadas por mais de um passo). Revisto com o autor em 2026-12-03.

#### Scenario: Entrou na área do próximo passo

- **WHEN** o passo atual pede "vá para Grelwood" e chega `AreaChanged("g1_4")`
- **THEN** o passo de Grelwood vira o atual, e o HUD atualiza em até 1 frame após o evento

Cidades e áreas revisitadas (hubs) MUST avançar o guia só quando forem o próximo passo, nunca pulando passos. O HUD MUST NOT listar recompensas "perdidas": o log não diz se o jogador pegou a recompensa, e o aviso errava (decisão do autor em 2026-12-03). A recompensa permanente aparece só no passo da área que a dá.

#### Scenario: Morreu e reapareceu

- **WHEN** chega um evento de morte e depois `AreaChanged` para a cidade
- **THEN** o passo atual não muda

#### Scenario: Volta à cidade ou ao hub no meio do caminho

- **WHEN** o jogador volta a Jungle Ruins (já visitada) para ir a outra área
- **THEN** o guia não salta para o próximo passo de Jungle Ruins

#### Scenario: Voltou a uma área já passada

- **WHEN** o guia está em The Grim Tangle e chega `AreaChanged("g1_4")` (The Grelwood)
- **THEN** o passo de Grelwood volta a ser o atual, e entrar de novo em Grim Tangle avança o guia até ela

#### Scenario: Campanha real

- **WHEN** a campanha gravada num `Client.txt` real é reproduzida (`examples/replay_guide.rs`)
- **THEN** o guia acompanha os atos sem travar, inclusive quando o jogador volta a uma área

### Requirement: Recompensas importantes destacadas

Cada passo MUST listar as recompensas de missão daquela etapa. Recompensas permanentes MUST ser marcadas como **importantes**, e passos com recompensa importante MUST aparecer mesmo com "mostrar opcionais" desligado. Recompensas permanentes incluem:
- pontos de passiva;
- resistências;
- espírito;
- vida;
- pontos de ascendência.

#### Scenario: Missão com ponto de passiva

- **WHEN** a área atual contém uma missão que dá ponto de passiva
- **THEN** o HUD mostra a missão em destaque, com o ícone da recompensa e o texto "não pule"

### Requirement: Alerta de nível

O sistema SHOULD comparar o nível do personagem com o nível da área do próximo passo. Se o personagem estiver mais de 3 níveis abaixo, SHOULD avisar.

#### Scenario: Personagem atrasado

- **WHEN** o personagem está no nível 14 e a próxima área é de nível 19
- **THEN** o HUD mostra "5 níveis abaixo da próxima área"

### Requirement: Progresso persistido por personagem

O passo atual e os passos concluídos MUST ser gravados por personagem e restaurados ao reabrir o app.

#### Scenario: Reabrir o app

- **WHEN** o app é fechado no ato 2 e reaberto
- **THEN** o HUD volta ao mesmo passo do ato 2 para aquele personagem

### Requirement: Atlas pós-campanha (fase 2)

Após a campanha, o sistema MAY sugerir a progressão do atlas. Isso inclui os próximos mapas e as recompensas de progressão do endgame. O detalhamento fica para uma spec própria.
