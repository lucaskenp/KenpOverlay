---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
governs: [SPEC-0002, SPEC-0003]
---

# ADR-0004: Dados do jogo gerados por scripts e guia de campanha autoral

## Context and Problem Statement

O overlay precisa de dados do PoE2: áreas e IDs, missões e recompensas, bases e modificadores de itens com seus tiers, nomes em pt-BR. Também precisa de um roteiro de campanha. De onde vêm esses dados, e como mantê-los corretos a cada liga ou patch?

## Decision

* Dados do jogo ficam em `data/` (JSON versionado) e são **gerados por scripts de import**, nunca editados à mão. Cada arquivo registra a origem e a versão do patch.
* Fontes permitidas:
  * poe2db (nomes `/us/` e `/pt/`, missões, mods)
  * dados do Exile-UI (`areas 2.json`, `item mods 2.json`, `item bases 2.json`, MIT)
  * dados do Guia do Exilado (MIT)
* Dados derivados de projetos MIT MUST manter o aviso de copyright em `NOTICE.md`.
* O **roteiro da campanha é autoral**: escrito por nós com base nos dados (IDs de área, missões, recompensas). Não copiamos o texto dos guias do Exile-UI, do Guia do Exilado, do exile-leveling nem de outros.

## Alternative

Escrever os dados à mão: rápido no começo, mas sai do ar a cada patch e é impossível de auditar. Descartado.

## Consequences

* Good, because atualizar a liga vira rodar um script e revisar o diff
* Good, because as licenças ficam claras
* Bad, because cada fonte tem formato próprio e o primeiro import dá trabalho

## More Information

* Exemplo de pipeline: `references/guia-do-exilado/scripts/import-*.mjs` e `NOTICE.md`
