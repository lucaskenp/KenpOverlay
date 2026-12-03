---
status: accepted
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
---

# ADR-0007: Faixa de XP calculada com a regra documentada do PoE2

## Context and Problem Statement

O autor quer ver no HUD se o personagem está na faixa ideal de XP para a área atual. A primeira pesquisa achou só a
regra do PoE1 (faixa simétrica e expoente 1.5) e a menção a um "bônus de catch-up" na 0.5.5. Qual regra usar?

## Decision

Usar a regra da [Path of Exile 2 Wiki, Experience](https://www.poe2wiki.net/wiki/Experience), lida em 2026-12-03:

- **Diferença efetiva:**
  - personagem **acima** do nível do monstro: `nível_personagem − nível_monstro`. A penalidade começa já no 1º nível
    acima;
  - personagem **abaixo**: só conta o que passa da folga, `max(0, nível_monstro − (nível_personagem + folga))`;
  - folga: +3 (personagem nv 1–15), +4 (16–31), +5 (32–47), +6 (48–63), +7 (64+).
- **Penalidade de diferença:** `max(((nv + 5) / (nv + 5 + dif^2.5))^1.3, 0.01)`.
- **Penalidade de nível alto**, para nv 66+: `0.985^max(nv−65,0) × 0.925^max(nv−90,0) × 0.530^max(nv−95,0)`. Vale
  para qualquer área, então o HUD não a usa para dizer se a área "está boa".
- O nível da área (`Generating level N`) é usado como nível dos monstros.
- **Não há bônus de catch-up.** O que a wiki descreve é a folga para baixo.

## Alternative

Usar a regra do PoE1, com faixa simétrica `3 + nv/16` e expoente 1.5: mostraria XP cheio para um personagem acima do
nível da área, o que o PoE2 não faz. Descartado.

## Consequences

* Good, because a fonte é específica do PoE2 e traz exemplos que viram testes
* Bad, because é uma wiki da comunidade: se um patch mudar a regra, `crates/core/src/xp.rs` precisa ser revisado
  (registrar no backlog da 1.0)
