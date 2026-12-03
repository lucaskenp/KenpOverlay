---
status: draft
date: 2026-12-03
implements: [ADR-0001, ADR-0002, ADR-0006]
---

# SPEC-0005: Shell do overlay (janelas, foco, atalhos e desempenho)

## Graph Edges

- **Implements:** [ADR-0001](../../../adrs/ADR-0001-stack-rust-egui-overlay.md) — egui/wgpu
- **Implements:** [ADR-0002](../../../adrs/ADR-0002-conformidade-politica-ggg.md) — atalhos só com o PoE2 em foco
- **Implements:** [ADR-0006](../../../adrs/ADR-0006-build-reprodutivel-e-qualidade.md) — núcleo testável, perfil de desempenho

## Overview

É o processo que hospeda tudo:
- HUD da campanha;
- tooltip de item e preço;
- janela de configurações;
- detecção de foco do jogo;
- atalhos globais;
- metas de latência e consumo.

## Requirements

### Requirement: Janelas de overlay

O HUD e os tooltips MUST ser janelas transparentes, sem borda, sempre no topo e fora da barra de tarefas. O HUD MUST deixar o clique passar para o jogo (click-through), exceto quando o jogador ativa o modo de edição para mover e redimensionar. A posição e o tamanho de cada janela MUST ser persistidos.

#### Scenario: Clique sobre o HUD

- **WHEN** o jogador clica no jogo em um ponto coberto pelo HUD
- **THEN** o clique chega ao jogo

### Requirement: Visível só com o jogo em foco

O sistema MUST detectar a janela em primeiro plano pela classe `POEWindowClass` e pelo título, via user32. Os overlays MUST ficar ocultos quando outra janela estiver em foco, exceto as próprias janelas do app. A verificação MUST ser feita por evento (`SetWinEventHook` com `EVENT_SYSTEM_FOREGROUND`) e não por polling contínuo. O sistema MUST NOT abrir handle do processo do jogo.

#### Scenario: Alt+Tab para o navegador

- **WHEN** o jogador troca para o navegador
- **THEN** os overlays somem em até 1 frame, e os atalhos globais são desregistrados

### Requirement: Atalhos

Os atalhos MUST ser configuráveis, e cada um MAY ficar em branco (desligado). Eles MUST ficar registrados somente enquanto o PoE2 estiver em foco. Cada tecla MUST disparar no máximo uma ação no jogo.

#### Scenario: Atalho em branco

- **WHEN** o jogador apaga o atalho de preço
- **THEN** nenhuma tecla aciona a consulta de preço

### Requirement: Metas de desempenho

O sistema MUST cumprir, medido no build release:
- latência p95 < 50 ms entre a tecla e o tooltip visível (sem contar a rede);
- CPU média < 1 % em repouso com o jogo aberto;
- memória privada < 80 MB (revisado em 2026-12-03: o spike do ADR-0001 mediu 62–63 MB com o renderer glow, quase tudo vindo do driver de vídeo);
- zero redesenhos por segundo quando nada muda (renderização sob demanda).

Os benchmarks `criterion` dos parsers MUST rodar no CI e falhar em regressão acima de 20 %.

#### Scenario: Repouso

- **WHEN** o jogo está aberto e nenhum evento chega por 60 s
- **THEN** o app não redesenha nenhum frame nesse período

### Requirement: Modo de teste sem o jogo

O app MUST aceitar um modo de desenvolvimento com três partes:
1. um `Client.txt` falso, para simular eventos;
2. foco do jogo simulado;
3. captura das janelas em PNG seguida de saída.

Com isso, cada tela pode ser conferida no CI, seguindo a ideia do `GDE_SNAPSHOT_*` do Guia do Exilado.

#### Scenario: Snapshot do tooltip

- **WHEN** o app roda com `--snapshot-item fixtures/bota.txt --snapshot-dir out/`
- **THEN** grava `out/item.png` e encerra com código 0

### Requirement: Idioma

A interface MUST existir em pt-BR e en, com todas as strings em arquivos de tradução. Nomes do jogo (itens, áreas, mods) MUST seguir o idioma do *jogo*, configurado separadamente do idioma da interface.
