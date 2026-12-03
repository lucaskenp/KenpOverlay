---
status: draft
date: 2026-12-03
implements: [ADR-0005]
requires: [SPEC-0003]
---

# SPEC-0004: Consulta de preço no trade ("esse item é bom?")

## Graph Edges

- **Implements:** [ADR-0005](../../../adrs/ADR-0005-consulta-trade-e-precos.md) — trade oficial + poe.ninja, com limite de requisições
- **Requires:** [SPEC-0003](../item-evaluation/spec.md) — parser de item

## Overview

Com uma tecla, o overlay estima quanto um item vale:
- busca itens parecidos no site oficial de trade (raros e únicos);
- ou consulta a tabela do poe.ninja (moedas e itens comuns).

O resultado é um veredito simples: **vale vender / vale pouco / lixo**, com a faixa de preço.

## Requirements

### Requirement: Montagem da busca

A partir do item interpretado, o sistema MUST montar uma busca com os modificadores relevantes, usando os IDs de stat do trade. Os valores ficam em uma faixa: por padrão, de 90 % do valor do item para cima. O jogador MUST poder ligar e desligar cada modificador e reenviar a busca. A liga MUST ser configurável, com a liga atual como padrão.

#### Scenario: Raro com 4 mods relevantes

- **WHEN** o jogador consulta um anel com vida, duas resistências e velocidade de ataque
- **THEN** a busca inclui esses 4 stats com mínimo de 90 % de cada valor, e o tooltip mostra as 10 ofertas mais baratas

### Requirement: Limite de requisições e cache

Toda requisição MUST passar pelo módulo `net`, que:
- lê os cabeçalhos `X-Rate-Limit-*`;
- não entra em fila quando a espera passa de 1,5 s: mostra "aguarde N s";
- guarda em cache por 5 min as buscas com corpo idêntico.

Acessos a hosts fora da lista MUST falhar em tempo de compilação ou de execução, com um teste cobrindo esse caso.

#### Scenario: Limite atingido

- **WHEN** o servidor responde com `Retry-After: 10`
- **THEN** nenhuma nova requisição é feita por 10 s, e o overlay mostra "trade em espera: 10 s"

### Requirement: Moedas e itens comuns

Moedas, essências, runas e afins MUST ser precificados pela tabela do poe.ninja guardada em memória. A tabela é atualizada no máximo a cada 31 min, e só para tipos usados nos últimos 20 min.

#### Scenario: Consultar uma moeda

- **WHEN** o jogador consulta um Exalted Orb
- **THEN** o valor aparece sem nenhuma requisição ao site de trade

### Requirement: Veredito

O sistema MUST resumir o resultado em um veredito:
- **vale vender**: o preço mediano das 10 ofertas mais baratas está acima de um limite configurável (padrão: 1 Exalted Orb);
- **vale pouco**;
- **sem ofertas**.

O sistema MUST mostrar também a faixa de preço e um link para abrir a busca no navegador. O veredito MUST deixar claro que é uma estimativa.

#### Scenario: Sem ofertas parecidas

- **WHEN** a busca não retorna nenhuma oferta
- **THEN** o veredito é "sem ofertas parecidas", com a sugestão de afrouxar os filtros

### Requirement: Privacidade

O sistema MUST NOT enviar a terceiros dados do personagem, da conta ou da máquina além da busca do item. O User-Agent MUST identificar o app sem dados pessoais.
