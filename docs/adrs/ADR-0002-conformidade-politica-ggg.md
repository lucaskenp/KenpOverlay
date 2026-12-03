---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
governs: [SPEC-0001, SPEC-0003, SPEC-0004, SPEC-0005]
---

# ADR-0002: Interagir com o jogo apenas pelos meios que a GGG aceita

## Context and Problem Statement

Uma ferramenta que viola a política de terceiros da GGG pode causar o banimento de quem a usa. O overlay precisa saber o estado do personagem e do item em tempo real. Quais canais de leitura e de ação são permitidos?

## Decision

O overlay SÓ obtém informação por três canais:
1. Ler o arquivo de log `Client.txt` que o jogo grava em disco.
2. Ler a área de transferência **uma vez por tecla do jogador**, com o PoE2 em foco (item copiado com Ctrl+Alt+C).
3. Ver qual janela está em primeiro plano (classe e título, via user32).

Ações no jogo seguem a regra "uma tecla do jogador = no máximo uma ação": enviar Ctrl+Alt+C, uma mensagem de chat, ou Ctrl+F e colar uma busca. Ações só acontecem com o PoE2 em foco e nunca por timer ou evento do log. Atalhos globais ficam registrados apenas enquanto o PoE2 está em foco.

Fica proibido:
- ler ou escrever memória do jogo;
- injetar código ou DLL;
- abrir handle do processo do jogo;
- capturar a tela ou fazer OCR;
- interceptar pacotes;
- automatizar várias ações por tecla.

## Alternative

Ler a memória do jogo ou fazer OCR da tela daria mais dados (vida, buffs, inventário), mas viola a política e coloca a conta do jogador em risco. Descartado.

## Consequences

* Good, because segue o mesmo modelo do Exile-UI, do Guia do Exilado, do Exiled Exchange 2 e do PoE Overlay
* Bad, because o "personagem atual" fica limitado ao log (nível, classe, área, mortes), aos itens que o jogador copia e a imports de build (ver ADR-0003)

## More Information

* Resumo das regras com fontes: `references/guia-do-exilado/docs/POLITICAS_GGG.md`
* Fonte oficial: https://www.pathofexile.com/developer/docs (seção de políticas)
