---
status: draft
date: 2026-12-03
implements: [ADR-0002, ADR-0003, ADR-0004]
requires: [SPEC-0001, SPEC-0005]
---

# SPEC-0003: Avaliação de itens para o personagem atual

## Graph Edges

- **Implements:** [ADR-0002](../../../adrs/ADR-0002-conformidade-politica-ggg.md) — leitura do item só pela área de transferência, por tecla
- **Implements:** [ADR-0003](../../../adrs/ADR-0003-fonte-estado-personagem.md) — comparação com o equipamento guardado
- **Implements:** [ADR-0004](../../../adrs/ADR-0004-dados-do-jogo-e-guia-autoral.md) — tiers e bases vindos de dados gerados
- **Requires:** [SPEC-0001](../character-state/spec.md), [SPEC-0005](../overlay-shell/spec.md)

## Overview

O jogador passa o mouse sobre um item e aperta uma tecla. O overlay copia o item (Ctrl+Alt+C), interpreta o texto e responde em um tooltip:
- se o item é melhor ou pior que o equipado no mesmo slot;
- quais modificadores importam para a build;
- qual o tier de cada modificador.

## Requirements

### Requirement: Captura do item

Ao apertar a tecla de item com o PoE2 em foco, o sistema MUST:
1. enviar **uma** combinação Ctrl+Alt+C;
2. ler a área de transferência uma vez, esperando no máximo 300 ms pela mudança;
3. restaurar o conteúdo anterior da área de transferência.

Se o texto não for um item do PoE2, MUST fechar sem erro visível.

#### Scenario: Item copiado com sucesso

- **WHEN** o jogador aperta a tecla sobre uma bota rara
- **THEN** o tooltip aparece em até 100 ms após o texto chegar à área de transferência

#### Scenario: Fora do jogo

- **WHEN** o PoE2 não está em primeiro plano
- **THEN** a tecla não faz nada (o atalho nem está registrado)

### Requirement: Parser de item

O parser MUST extrair:
- classe;
- raridade;
- nome e base;
- nível do item;
- requisitos;
- propriedades (defesas, dano, DPS calculado para armas);
- sockets/runas;
- implícitos;
- explícitos (com tipo: prefixo, sufixo, rune, desecrated, corrupted).

MUST aceitar o texto copiado de cliente em inglês e em português. O português é mapeado para o inglês por uma tabela gerada (ADR-0004). O parser MUST ser puro e testado com fixtures reais de cada classe de item.

#### Scenario: Cliente em português

- **WHEN** o texto copiado vem do cliente em pt-BR
- **THEN** o resultado é idêntico ao do mesmo item copiado do cliente em inglês

### Requirement: Snapshot do equipamento

O jogador MUST poder marcar um item copiado como "equipado no slot X". O sistema guarda o item por personagem e por slot, com data e hora. O tooltip MUST mostrar há quanto tempo cada snapshot foi atualizado.

#### Scenario: Primeiro uso

- **WHEN** não há snapshot para o slot do item avaliado
- **THEN** o tooltip mostra a avaliação do item sozinho e um botão "definir como equipado"

### Requirement: Comparação com o equipado

Para itens do mesmo slot, o sistema MUST calcular a diferença por estatística: vida, energia, resistências, atributos, DPS e defesas. Cada diferença MUST ser ponderada pelos pesos da build: do PoB importado, se houver, ou um preset por classe. O resultado MUST ser um veredito com as 3 principais razões:
- **melhor**;
- **troca lateral**;
- **pior**.

O sistema MUST NOT recomendar um item que o personagem não pode equipar (requisitos de nível ou atributo); nesse caso, MUST dizer em qual nível poderá equipar.

#### Scenario: Item melhor

- **WHEN** a bota nova tem +40 de vida e +25 % de resistência a fogo, e a equipada não tem resistência a fogo
- **THEN** o veredito é "melhor", com as razões "+25 % fogo (resistência faltando)" e "+40 vida"

#### Scenario: Requisito não atendido

- **WHEN** o item exige nível 30 e o personagem é nível 26
- **THEN** o veredito é "equipável no nível 30", sem marcar como melhor

### Requirement: Resistências faltando

O sistema SHOULD considerar o limite de resistências do personagem. No fim da campanha, a penalidade de resistência aumenta. O sistema SHOULD dar peso extra a resistências que estão abaixo do limite somando todo o equipamento guardado.

### Requirement: Tier dos modificadores

Cada modificador MUST mostrar o seu tier e quão bem rolou: a porcentagem entre o mínimo e o máximo do tier. Os dados vêm de `data/item-mods.json`.

#### Scenario: Mod bem rolado

- **WHEN** o item tem "+89 to maximum Life" e o tier vai de 80 a 89
- **THEN** o tooltip mostra "T1 · 100 %"
