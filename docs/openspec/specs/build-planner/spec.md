---
status: draft
date: 2026-12-03
implements: [ADR-0009, ADR-0002]
---

# SPEC-0007: Builds do Build Planner

## Graph Edges

- **Implements:** [ADR-0009](../../../adrs/ADR-0009-builds-do-build-planner.md) — importar o arquivo baixado, sem rede
- **Implements:** [ADR-0002](../../../adrs/ADR-0002-conformidade-politica-ggg.md) — só arquivos que o jogo lê

## Overview

O jogador baixa a build no site do influenciador. O KenpOverlay encontra o arquivo em Downloads, instala na pasta
`BuildPlanner` do jogo e, quando o guia muda, troca a versão antiga guardando um backup.

## Requirements

### Requirement: Pastas

O app MUST usar a pasta Documentos do Windows (Known Folder, que segue o OneDrive) para montar
`My Games\Path of Exile 2\BuildPlanner`, e a pasta Downloads do Windows para a busca. Se `My Games\Path of Exile 2` não
existir, a seção MUST dizer que o jogo ainda não criou a pasta e MUST NOT criar nada. Se só `BuildPlanner` faltar, o
app MUST criá-la na primeira instalação.

#### Scenario: Jogo nunca aberto

- **WHEN** `Documentos\My Games\Path of Exile 2` não existe
- **THEN** o menu mostra "Abra o jogo uma vez para ele criar a pasta" e nenhum botão de instalar

### Requirement: Arquivo válido

Um `.build` MUST ser um objeto JSON com `name` de texto não vazio e MUST ter no máximo 1 MiB. Um `.zip` MUST ter no
máximo 16 MiB e 64 entradas; só as entradas `.build` válidas contam, e um ZIP sem nenhuma é ignorado. O nome gravado
MUST ser só o último componente do nome, terminado em `.build`, sem `< > : " | ? *`, barras ou caracteres de controle,
e sem começar com ponto.

#### Scenario: Caminho malicioso no ZIP

- **WHEN** um ZIP traz a entrada `../../Startup/x.build`
- **THEN** o arquivo é gravado como `BuildPlanner\x.build`, nunca fora da pasta

#### Scenario: JSON inválido

- **WHEN** um `.build` não é JSON ou não tem `name`
- **THEN** ele é ignorado e os outros do mesmo ZIP continuam valendo

### Requirement: Busca em Downloads

Ao abrir o menu e ao clicar em "Procurar de novo", o app MUST listar os `.build` e os `.zip` com `.build` da pasta
Downloads (sem subpastas) modificados nos últimos 14 dias, do mais novo para o mais antigo. Cada pacote MUST mostrar
um estado: **nova** (nenhuma build com o mesmo `link` ou nome de arquivo instalada), **atualização** (há builds do
mesmo guia com conteúdo diferente, ou o pacote tirou alguma) ou **já instalada** (todos os arquivos iguais aos da
pasta).

#### Scenario: ZIP do Mobalytics baixado de novo

- **WHEN** o jogador baixa de novo o ZIP de um guia já instalado e uma etapa mudou
- **THEN** o pacote aparece como "atualização"

### Requirement: Instalação com backup

"Instalar" MUST gravar cada `.build` do pacote na pasta `BuildPlanner` com arquivo temporário e `rename`. Antes de
sobrescrever um arquivo diferente, o app MUST movê-lo para `BuildPlanner\backup\<AAAAMMDD-HHMMSS>\`. Builds já
instaladas com o mesmo `link` do pacote e que não estão nele MUST ir para o mesmo backup. Arquivos iguais MUST NOT ser
regravados. Nada MUST ser apagado.

#### Scenario: Guia tirou uma etapa

- **WHEN** a versão instalada tinha "Early" e "Endgame" e o pacote novo, do mesmo `link`, só "Endgame"
- **THEN** "Early" vai para o backup e "Endgame" é atualizada

### Requirement: Builds instaladas

O menu MUST listar as builds da pasta `BuildPlanner` (nome, autor). "Abrir guia" MUST abrir o `link` no navegador
padrão só se ele começar com `https://`. "Remover" MUST mover o arquivo para o backup.

#### Scenario: Link estranho

- **WHEN** o `link` de uma build é `file:///C:/x.exe`
- **THEN** o botão "Abrir guia" não aparece

### Requirement: Sem rede

A seção de builds MUST NOT fazer requisições de rede (ADR-0009).
