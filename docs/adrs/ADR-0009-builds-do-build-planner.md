---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
extends: [ADR-0002]
governs: [SPEC-0007]
---

# ADR-0009: Builds do Build Planner importadas do arquivo baixado, sem rede

## Context and Problem Statement

O autor quer seguir builds de influenciadores no Build Planner do jogo e trocar pela versão nova quando o guia mudar.
O jogo lê arquivos `.build` (JSON) da pasta `Documentos\My Games\Path of Exile 2\BuildPlanner` e percebe arquivos novos
sozinho ([documentação da GGG](https://www.pathofexile.com/developer/docs/game)). Como levar o arquivo do site até a
pasta com o mínimo de trabalho para o jogador?

Fatos levantados em 2026-12-03 (detalhes em `docs/backlog.md`, item 3):
* O Mobalytics monta no navegador um ZIP com um `.build` por etapa do guia, a partir da API GraphQL privada. Não há URL
  de arquivo. Cada `.build` traz `author` e `link` (a página do guia).
* O poe.ninja também gera o arquivo no navegador. O Maxroll não exporta `.build`.
* Os termos de uso do Mobalytics proíbem baixar conteúdo por software que não seja um navegador comum e proíbem
  engenharia reversa.

## Decision

* O jogador baixa o arquivo **pelo navegador**, como o site oferece. O app **não acessa a rede** para builds.
* No menu, a seção "Builds" procura na pasta Downloads do Windows os `.build` e os `.zip` com `.build` dentro,
  modificados nos últimos 14 dias, e mostra cada um como *nova*, *atualização* ou *já instalada*.
* "Instalar" grava os `.build` na pasta `BuildPlanner`. Um pacote é uma **atualização** quando traz o mesmo `link` de
  builds já instaladas. Nesse caso, as builds antigas desse guia que mudaram ou que saíram do pacote vão para
  `BuildPlanner\backup\<data-hora>\`. Nada é apagado.
* "Abrir guia" abre o `link` da build no navegador padrão (só `https://`). É assim que o jogador confere se o guia mudou
  e baixa de novo.
* Arquivos vindos de fora são dados não confiáveis: o nome vira só o último componente, terminado em `.build` e sem
  caracteres inválidos no Windows; cada `.build` tem no máximo 1 MiB, e o ZIP no máximo 16 MiB e 64 entradas; o JSON
  precisa ser um objeto com `name` de texto. A gravação usa um arquivo temporário e `rename`, para o *File Watcher* do
  jogo nunca ler um arquivo pela metade.
* Conformidade (ADR-0002): só se grava numa pasta que o jogo lê, como um filtro de loot. Nada na memória ou no processo
  do jogo.

## Alternatives

* **Baixar pela API GraphQL do Mobalytics:** fere os termos de uso e quebra quando o site muda. Descartado em
  2026-12-03; pode voltar se o Mobalytics autorizar por escrito.
* **Inscrição oficial em `pathofexile2.com/my-account/builds`:** a GGG mantém a build atualizada sozinha, mas só para
  builds publicadas lá. Fica como dica no menu, não exige código.
* **Vigiar a pasta Downloads o tempo todo:** dispensaria o clique em "procurar", mas o app ficaria lendo arquivos sem o
  jogador pedir. A busca roda ao abrir o menu e pelo botão.

## Consequences

* Good, because funciona com qualquer site que gere `.build` (Mobalytics, poe.ninja, arquivo de amigo) e não quebra
  quando o site muda
* Good, because nenhuma requisição de rede nova: a lista de hosts do ADR-0005 não muda
* Bad, because atualizar exige o jogador baixar de novo no navegador; o app só aponta o guia
