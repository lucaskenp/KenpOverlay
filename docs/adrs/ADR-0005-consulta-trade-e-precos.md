---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
extends: [ADR-0002]
governs: [SPEC-0004]
---

# ADR-0005: Preços pelo site oficial de trade e pelo poe.ninja, com módulo de rede único e limite de requisições

## Context and Problem Statement

Para responder "esse item é bom ou não no trade", o overlay precisa de preços. O site de trade da GGG bloqueia IPs que passam do limite de requisições. Como consultar preços sem arriscar o IP do jogador e sem enviar dados pessoais?

## Decision

* Toda a rede passa por **um único módulo** (`crates/net`), com uma lista fechada de hosts: `www.pathofexile.com` e `poe.ninja`.
* **Itens raros e únicos**: uma busca no site de trade por ação do jogador (`/api/trade2/search` + `fetch`), seguindo o modelo do Exiled Exchange 2 e do `trade.cjs` do Guia do Exilado.
* **Moedas e itens comuns** (currency, essências, runas etc.): tabela do poe.ninja em memória, com o mesmo ritmo do Guia do Exilado:
  * atualização no máximo a cada 31 min;
  * só para tipos usados nos últimos 20 min.
* O módulo MUST ler e respeitar os cabeçalhos `X-Rate-Limit-*` e `Retry-After`.
  * Se a espera passar de 1,5 s, não entra em fila: avisa o jogador.
* Buscas iguais ficam em cache por 5 min.
* O User-Agent identifica o app, sem e-mail.
* Nada do jogador é enviado além da consulta do item.

## Alternative

Consultar o trade continuamente em segundo plano daria preços "sempre prontos", mas estoura o limite e viola o espírito de "uma ação por tecla". Descartado.

## Consequences

* Good, because o risco de bloqueio é baixo e o comportamento é previsível
* Bad, because a primeira consulta de um item raro leva ~1–2 s (latência da rede, não do overlay)
* Bad, because os endpoints `/api/trade2/*` não são documentados e podem mudar; o módulo MUST isolar o formato para facilitar a correção

## More Information

* `references/guia-do-exilado/electron/trade.cjs`
* `references/guia-do-exilado/docs/POLITICAS_GGG.md`, item 3 dos "Pontos de atenção"
