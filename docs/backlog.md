# Backlog do KenpOverlay

Ideias combinadas com o autor, para as próximas sessões. Cada item vira uma spec (`docs/openspec/specs/`) antes do
código.

## 1. Barra de faixa de XP (pedido em 2026-12-03)

**FEITO em 2026-12-03.** A regra veio da Path of Exile 2 Wiki e está no ADR-0007, que substitui a pesquisa abaixo.
Não existe bônus de catch-up: o "bônus" é a folga para baixo. O código está em `crates/core/src/xp.rs`, `session.rs`
(`XpView`) e `hud.rs` (`xp_diff`). Também aparece nos mapas, sozinha, e liga ou desliga no menu ("Mostrar faixa de XP").
Revisto com o autor em 2026-12-03: em vez de linha e barra, o HUD mostra só a diferença de nível (`-3`, `0`, `+2`)
ao lado do personagem, na cor do XP (verde = cheio, até vermelho).
O texto abaixo fica como histórico.

**Objetivo:** uma linha na parte de baixo do HUD dizendo se o personagem está na faixa ideal de XP para a área atual, e
quantos níveis está fora dela.

Exemplos do autor:

```
Área nv 2   ·  Personagem nv 7   →  acima da faixa: sem bônus de XP
Área nv 45  ·  Personagem nv 39  →  abaixo da faixa: com penalidade de XP
```

### Dados já disponíveis (sem nada novo)

- **Nível da área:** vem da linha `Generating level N area "..."` do `Client.txt`, já lida em `AreaInfo.level` (`crates/core/src/character.rs`).
- **Nível do personagem:** vem de `is now level N`, em `Character.level`.
- Para os níveis de monstro valerem, a área atual precisa ser de campanha ou mapa. Em cidade e hideout a barra fica escondida.

### Regra de penalidade (pesquisada em 2026-12-03; CONFERIR antes de implementar)

Fonte principal: [PoE Wiki, Experience](https://www.poewiki.net/wiki/Experience). Ela descreve o **PoE1**. Para o PoE2,
um guia diz que a mecânica é a mesma, mas sem fonte oficial.

- **Faixa segura** = `3 + floor(nível_do_personagem / 16)`. Ex.: personagem nv 24 tem faixa de 4 níveis.
- **Diferença efetiva** = `max(0, |nível_da_área − nível_do_personagem| − faixa_segura)`.
  Ex. da wiki: personagem nv 24, monstros de nv 20 a 28 dão diferença efetiva 0; nv 19 ou 29 dão 1.
- **Multiplicador de XP** (curva clássica, citada em fórum):
  `((nv + 5) ^ 1.5) / ((nv + 5 + dif_efetiva ^ 2.5) ^ 1.5)`, com mínimo de 1% do XP bruto.
- **Possível particularidade do PoE2 0.5.5:** existe um bônus de "catch-up" para personagem **abaixo** do nível na
  campanha ([timesaver.gg](https://timesaver.gg/blog/poe2-underleveled-campaign-xp-penalty-catch-up-0-5-5)). Isso
  pode inverter a leitura de "abaixo = penalidade" na campanha. **Ler essa página e confirmar antes de escrever a
  regra**: é provavelmente o "bônus de XP" que o autor citou no 1º exemplo.
- Outras fontes usadas na pesquisa: [fórum oficial, penalidade no Ruthless](https://www.pathofexile.com/forum/view-thread/3342827),
  [calculadora de XP para PoE2](https://west-games.com/poe2-experience-calculator/),
  [Mobalytics, ganho de XP no endgame](https://mobalytics.gg/poe-2/guides/endgame-power-leveling-experience-gain).

### Proposta de implementação

1. Confirmar a regra do PoE2 (faixa, curva, catch-up) e registrar num ADR curto, com as fontes.
2. `crates/core/src/xp.rs` (puro): `fn xp_band(char_level, area_level) -> XpBand { safe_range, effective_diff, multiplier, status }`,
   com `status` ∈ {`NaFaixa`, `AcimaSemBonus`, `AbaixoComPenalidade`, ...}. Testes com a tabela da wiki.
3. `session.rs`: incluir a faixa no `HudView`.
4. `hud.rs`: uma linha compacta no rodapé, por exemplo `Área 45 · Você 39 · −3 fora da faixa · XP 62%`, com cor verde
   (na faixa), amarela (perto do limite) e vermelha (penalidade). Opção no menu para ligar e desligar.
5. Conferir no jogo com um personagem real e mostrar a captura ao autor.

## 2. Publicar no GitHub com releases e atualização automática (pedido em 2026-12-03)

**CÓDIGO FEITO em 2026-12-03** (ADR-0008, SPEC-0006):
- `crates/net` (`vibe-net`) é o único módulo de rede: verificação de versão, download e instalação verificada;
- `xtask keygen | check-tag | dist [--sign]` monta o ZIP, o `SHA256SUMS` e a assinatura minisign;
- `.github/workflows/ci.yml` (cada push) e `release.yml` (cada tag `vX.Y.Z`);
- o menu tem a seção "Atualizações", e a bandeja mostra "Nova versão X disponível".

A chave pública está em `crates/net/src/update.pub`; a secreta em `%USERPROFILE%\.kenpoverlay\minisign.key`.
**Falta (depende do autor):** guardar um backup da chave secreta, cadastrar o segredo `MINISIGN_SECRET_KEY` no
GitHub e enviar a primeira tag (`v0.1.0`). A troca de versão pelo app só pode ser testada de ponta a ponta quando
houver duas releases.
O texto abaixo fica como histórico.

**Objetivo:** o autor joga com a versão estável enquanto o Claude desenvolve a próxima. Cada release no GitHub traz o
ZIP portátil, e o app avisa quando há versão nova e se atualiza sozinho.

Plano:
1. **Repositório:** `git init`, `.gitignore` já ignora `target/` e `references/`, licença MIT e o `NOTICE.md` existente.
   **Decisão do autor (2026-12-03): repositório público.** O app consulta as releases sem token.
   **Feito em 2026-12-03:** https://github.com/lucaskenp/KenpOverlay, branch `main`. Os commits usam, só neste
   repositório, a identidade `lucaskenp <82121749+lucaskenp@users.noreply.github.com>`, para não expor o nome real.
   Falta: GitHub Actions de release, atualizador e ADR de rede (passos 2 a 5).
2. **Build pelo GitHub Actions** em cada tag `vX.Y.Z`:
   - runner `windows-latest`, `cargo build --release --locked`;
   - `cargo test` e `clippy` antes do build;
   - ZIP portátil com `kenp-overlay.exe`, `data/`, `guide/`, `NOTICE.md` e `LICENSE`;
   - publicar o ZIP, o `SHA256SUMS` e uma assinatura.
3. **Verificar ao iniciar:** uma única requisição a `api.github.com/repos/<dono>/<repo>/releases/latest`. A versão é
   comparada com a do `Cargo.toml`, e o menu e a bandeja mostram "Nova versão X disponível".
4. **Atualizar pelo app:**
   - baixar o ZIP;
   - **verificar o SHA-256 e a assinatura** (chave pública embutida no app, ex.: minisign/ed25519). Sem isso, quem
     invadisse a conta do GitHub poderia distribuir um executável malicioso;
   - renomear o exe em uso para `.old` (o Windows permite), extrair o novo, reiniciar e apagar o `.old`.
   - Progresso e configurações ficam em `%APPDATA%\KenpOverlay`, então nada se perde.
5. **ADR novo** que estende o ADR-0005, porque a lista fechada de hosts de rede ganha `api.github.com` e o host de
   download das releases. A atualização é sempre confirmada pelo jogador, nunca silenciosa.
6. **Pendências que dependem do autor:** conta e nome do repositório no GitHub, instalar o GitHub CLI
   (`winget install --id GitHub.cli`; não estava instalado em 2026-12-03), `gh auth login`, e a decisão sobre
   assinatura de código do Windows (sem ela o SmartScreen avisa na primeira execução; o Guia do Exilado também não assina).

## 3. Builds de influenciadores no Build Planner do jogo (pedido em 2026-12-03)

**CÓDIGO FEITO em 2026-12-03** (ADR-0009, SPEC-0007), pelo caminho "importar o arquivo baixado" escolhido pelo autor:
`crates/platform/src/builds.rs` (validação, ZIP, instalação com backup), `shell.rs` (Documentos, Downloads, abrir
link) e a seção "Builds" do menu (`crates/app/src/builds.rs`). Testar sem mexer nas pastas reais:
`--build-planner-dir <pasta> --downloads-dir <pasta>`. **Falta:** conferir no jogo que o Build Planner lê as builds
instaladas. O texto abaixo fica como histórico.

**Objetivo:** com um botão no menu, baixar o arquivo de build de um influenciador (Mobalytics, Maxroll, poe.ninja),
colocá-lo no Build Planner do jogo e, depois, verificar se o autor atualizou a build e trocar pela versão nova.

Fatos (pesquisa de 2026-12-03):
- O jogo lê arquivos `.build` (JSON, formato descrito na
  [documentação de desenvolvedor da GGG](https://ru.pathofexile.com/developer/docs/game)) da pasta
  `Documentos\My Games\Path of Exile 2\BuildPlanner`. No jogo: árvore de passivas → botão Build Planner (canto superior
  esquerdo) → escolher a build.
- O [Mobalytics](https://mobalytics.gg/poe-2/guides/build-files) tem o download do arquivo na seção "Build Planner
  Export" de cada guia; o [poe.ninja](https://poe.ninja/posts/poe2-build-planner-prototype) gera o arquivo a partir de
  qualquer personagem; o [Maxroll](https://maxroll.gg/poe2/news/poe2planner-character-import-feature) tem o próprio planner.
- Nenhuma fonte confirmou um arquivo "por ato". O guia do influenciador pode ter vários arquivos (leveling, endgame).
- Conforme a GGG: só gravamos um arquivo numa pasta que o jogo lê, como os filtros de loot. Nada na memória do jogo.

Pesquisa de 2026-12-03 (2ª rodada), que **derruba a premissa de "links estáveis"**:
- [Documentação da GGG](https://www.pathofexile.com/developer/docs/game): formato "Version: 1 (Experimental)"; só
  `name` é obrigatório (`author`, `link`, `description`, `ascendancy`, `passives`, `skills`, `inventory_slots` são
  opcionais). O jogo tem um *File Watcher* na pasta `BuildPlanner` e precisa de pelo menos um `.build` válido para
  mostrar o botão. Não cita limite de tamanho nem regra de nome.
- **Inscrição oficial:** a mesma página diz que, ao se inscrever numa build pelo site (`pathofexile2.com/my-account/builds`,
  exige login), o jogo a carrega sozinho. Se os influenciadores publicarem lá, a atualização já vem da GGG, sem código nosso.
- **Mobalytics:** o botão "Download Build File" abre um modal e **monta um ZIP no navegador** (blob) com dados da API
  GraphQL privada (`mobalytics.gg/api/poe-2/v1/graphql/query`). Não existe URL de arquivo. Ex.: o guia Ice Shot
  Deadeye gerou `0.5.5 Fubgun Ice Shot Deadeye.zip` (13 KB) com `Early - ….build` dentro (um `.build` por etapa).
- **poe.ninja:** também gera o `.build` no navegador, num diálogo com opções, a partir de um personagem. Sem URL estável.
- **Maxroll:** não exporta `.build`.
- **Termos de uso do Mobalytics** ([mobalytics.gg/terms](https://mobalytics.gg/terms), "Last Updated: July 23, 2026"),
  lidos em 2026-12-03: proíbem acessar ou baixar conteúdo "through the use of any engine, software, tool, agent" que
  não seja um navegador comum, e proíbem engenharia reversa do software deles. Ou seja, **usar a API GraphQL pelo app
  fere os termos**. O autor tinha escolhido esse caminho; ficou parado até nova decisão (pedir autorização ao
  Mobalytics, ou importar o arquivo baixado pelo navegador).

Proposta original (antes da pesquisa acima):
1. No menu, "Builds": o jogador cola o link do guia uma vez. O app encontra o link de download do `.build`, baixa,
   valida o JSON e grava na pasta `BuildPlanner`, guardando a origem e um hash.
2. Botão "Verificar atualizações": uma requisição por build. Se o hash mudou, mostra "build atualizada" e troca o
   arquivo, guardando o anterior em `BuildPlanner\backup\`.
3. Começar pelo poe.ninja ou por links diretos de `.build`, que são estáveis. Ler a página do Mobalytics ou do Maxroll
   para achar o link quebra quando o site muda: isolar num módulo por site, com teste usando a página salva.
4. ADR estendendo a lista de hosts de rede (ADR-0005). Sem polling automático: só por botão, como o autor pediu.
5. A conferir antes: os termos de uso do Mobalytics e do Maxroll sobre download automatizado.

## 4. Detectar patch novo e extrair dados do jogo (pedido em 2026-12-03)

**Objetivo:** quando o jogo atualizar (ex.: 1.0 em 11/12/2026), o KenpOverlay avisa, e o Claude atualiza `data/` e
revisa o guia a partir dos próprios arquivos do jogo, sem o autor precisar pesquisar.

Parte A, detectar a atualização (simples, sem dúvida de regras):
- Ler o `buildid` em `steamapps\appmanifest_2694490.acf` (Steam) e/ou a versão no `Client.txt`. Se mudou desde a
  última execução, o HUD mostra "Jogo atualizado: o guia pode estar desatualizado".

Parte B, extrair dados dos arquivos instalados (datamining):
- Os dados ficam nos *bundles* da pasta do jogo, em tabelas `.datc64`. Destas sai a base do guia:
  - `WorldAreas`: ID, nome, ato, nível, se é cidade;
  - `Quests` e `QuestRewards`: missões e recompensas.

  Isso basta para gerar `data/areas.json` e as recompensas dos atos novos (Atos 5 e 6 da 1.0).
- **O que não está nos arquivos:** a rota recomendada, a ordem, as dicas e o que vale pular. Isso continua sendo
  escrito no `guide/act-N.json`, mas a partir dos dados extraídos, com bem menos pesquisa.
- Caminhos possíveis, do mais simples ao mais trabalhoso:
  1. **Importar de quem já extrai** (poe2db, exports da comunidade no formato RePoE): sai poucas horas depois do
     patch, e o ADR-0004 já aceita o poe2db como fonte. Um `xtask import-*` a mais.
  2. **Extrair localmente** com ferramentas da comunidade (ex.: poe-dat-viewer e os schemas das tabelas). Os bundles
     usam compressão Oodle, que depende da DLL que o próprio jogo instala. Mais frágil a cada patch.
- **Regras:** só se leem arquivos instalados em disco, com o jogo fechado ou não, sem tocar no processo do jogo; isso
  não fere o ADR-0002. Mesmo assim, extrair dados dos arquivos do jogo é zona cinzenta nos termos de uso da GGG
  (sites como o poe2db fazem isso abertamente, sem problema conhecido). Registrar num ADR antes de implementar o
  caminho 2.

## 5. Outras pendências já conhecidas

- Testar no jogo os cliques do menu, a troca de atalhos e o arrastar do HUD.
- Modo de captura automática das janelas (SPEC-0005 REQ "Modo de teste sem o jogo").
- Escala de tela do Windows acima de 100 % e vários monitores (ADR-0001, "Não verificado ainda").
- PoE2 1.0 (11/12/2026): reimportar `data/areas.json`, adicionar os Atos 5 e 6 e revisar os Interlúdios (`guide/README.md`).
- SPEC-0003 (avaliação de itens) e SPEC-0004 (preço no trade) ainda não começaram.
