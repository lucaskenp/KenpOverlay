# Como usar o Claude neste projeto (rápido e econômico)

Recomendações anotadas em 2026-12-03. Cada mensagem reenvia a conversa inteira ao modelo, então **contexto curto** e o
**modelo certo** são o que mais reduz tempo e tokens.

## 1. Modelo e esforço

| Tarefa | Modelo | Esforço |
|---|---|---|
| Arquitetura, ADRs, specs, bugs difíceis | Opus | alto |
| Implementar seguindo uma spec já escrita, refatorar, testes | Sonnet (padrão no `settings.json`) | médio |
| Leituras grandes, rodar build/testes, buscas no código | Haiku, via subagentes | baixo |

- O seletor de modelo e de esforço fica no app. Use esforço baixo para tarefas mecânicas: renomear, rodar build, formatar.
- O `/fast` acelera a resposta no mesmo modelo, quando o modelo suporta.

## 2. Contexto curto

- **Uma sessão por tarefa.** Ao terminar uma tarefa, comece outra sessão. O `CLAUDE.md`, os ADRs e as specs carregam o contexto do projeto.
- Use `/compact` quando a sessão ficar longa e for continuar nela. Use `/clear` ao trocar de assunto.
- **Seja específico.** Diga o arquivo e o requisito. Exemplo: "implemente o REQ 'Leitura incremental do Client.txt' da SPEC-0001 em `crates/core/src/log.rs`".
- Mantenha o `CLAUDE.md` enxuto, porque ele entra em toda mensagem. Detalhes vão para `docs/`, com um ponteiro de uma linha.
- Comece sessões de implementação citando o ADR ou a spec certos, em vez de pedir para o Claude "entender o projeto".

## 3. Plugins e skills

- **Prompt-coach do context-optimizer:** injeta uma nota ("Prompt quality: D") em toda mensagem. Desligue com
  `/cco config set quiet true`, ou com `"quiet": true` em `~/.claude-context-optimizer/config.json`.
- **Skills de Rust** (`~/.claude/skills`): cada uma soma a descrição ao contexto de toda sessão. Mantenha só as que estiver usando.
  Candidatas a remover agora: `domain-cli`, `m09-domain`, `m13-domain-error`, `m14-mental-model`, `rust-deps-visualizer` e
  `rust-trait-explorer`. Para reinstalar, copie de volta de
  `~/.claude/plugins/marketplaces/rust-skills/skills/`.
- **Subagentes baratos** (Haiku, do context-optimizer):
  - `scout`: leituras e buscas grandes no código. Devolve só a resposta com `arquivo:linha`.
  - `runner`: `cargo build`, `cargo nextest` e outros comandos com saída longa. Devolve só o que falhou.

  Peça explicitamente: "use o scout para…" ou "use o runner para rodar os testes".
- Não instale dois otimizadores de tokens que interceptam as mesmas ferramentas. O `ashlr` foi removido por isso: ele
  também sequestrava as respostas da sessão.

## 4. Hábitos

- Junte pedidos relacionados numa mensagem só, porque cada ida e volta reenvia o contexto inteiro.
- Em mudanças grandes, peça **"só o plano primeiro"**. Corrigir a direção antes do código sai mais barato que refazer.
- Fluxo do projeto: ADR → spec → implementação → `/sdd:check` (exige qmd) ou revisão com `pr-review-toolkit`.

## 5. Medir

- `/cco` mostra o custo e o tamanho do contexto da sessão atual, e `/cco audit` faz o resumo das sessões anteriores.
- A skill `explain-usage` ("explain my usage") mostra para onde foram os tokens desta sessão.
