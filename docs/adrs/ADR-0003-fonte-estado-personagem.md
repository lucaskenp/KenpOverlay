---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
extends: [ADR-0002]
governs: [SPEC-0001, SPEC-0003]
---

# ADR-0003: Estado do personagem montado a partir do log, de itens copiados e do import do PoB

## Context and Problem Statement

Para dizer "este item é melhor para o seu personagem" e "vá para tal área", o overlay precisa conhecer o personagem: nível, classe, área atual, equipamento e build. O ADR-0002 proíbe ler a memória do jogo. De onde vem esse estado?

## Decision Drivers

* Funcionar sem login e sem dados enviados a terceiros
* Atualizar em tempo real (nível e área mudam a cada minuto durante a campanha)
* Saber o equipamento atual, para comparar com itens novos
* Saber o que a build valoriza (atributos, resistências, tipo de dano)

## Considered Options

* A: log + equipamento copiado pelo jogador + import do Path of Building (PoB)
* B: API OAuth oficial da GGG (`account:characters`)
* C: perfil público do site (`character-window/get-items`)

## Decision Outcome

Chosen option: "A, com B como extensão futura opcional". A opção A funciona offline, sem conta e em tempo real, que é o que a progressão exige.

O estado do personagem combina três fontes:
1. **Log** (tempo real): nome, classe, nível, área, nível da área e mortes.
2. **Equipamento**: o jogador copia cada item equipado uma vez, e o app guarda por slot e por personagem, como o `Iteminfo_GearParse` do Exile-UI. Itens novos são comparados com esse snapshot.
3. **Build (opcional)**: código de exportação do PoB colado pelo jogador. Dele saem os pesos de atributos (ex.: prioriza vida, resistência a fogo, dano físico) e a árvore planejada.

### Consequences

* Good, because nada sai da máquina e não há credenciais
* Good, because o log entrega nível e área com atraso de ~0,5 s
* Bad, because o equipamento fica desatualizado se o jogador trocar um item sem copiar de novo; o overlay MUST mostrar a data do snapshot de cada slot
* Bad, because sem o PoB a recomendação usa pesos genéricos por classe, que são menos precisos

### Confirmation

* Testes com `Client.txt` de exemplo (fixtures) cobrindo login, troca de área, level up e morte
* Teste de round-trip: item copiado → parse → snapshot → comparação

## Pros and Cons of the Options

### A: log + itens copiados + PoB

* Good, because não precisa de rede nem de conta
* Good, because é o modelo comprovado pelas duas referências
* Bad, because o equipamento depende de uma ação manual do jogador

### B: API OAuth da GGG

* Good, because traz equipamento e passivas completos e oficiais
* Bad, because exige registrar o app na GGG e um fluxo OAuth; a API tem limite de requisições e não é tempo real
* Bad, because guardar tokens aumenta o risco

### C: perfil público

* Good, because não precisa de OAuth
* Bad, because só funciona com o perfil público e usa um endpoint não documentado, sujeito a mudança e a bloqueio

## More Information

* Ver `references/Exile-UI/modules/item-checker.ahk` (`Iteminfo_GearParse`, `Iteminfo_Compare`) e `references/Exile-UI/modules/client log.ahk` (`Log_Parse`)
