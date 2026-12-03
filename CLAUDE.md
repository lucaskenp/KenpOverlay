# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

**KenpOverlay**: overlay em **Rust** para **Path of Exile 2** (Windows). O repositório ainda se chama VibeFinance e os crates internos usam o prefixo `vibe-`. O foco é a progressão do personagem em tempo real:
- campanha: onde ir, quais missões fazer e quais recompensas pegar;
- itens: avaliar um item comparado com o que o personagem já usa;
- trade: dizer se um item vale a pena.

O protótipo `spikes/overlay-window` validou o ADR-0001; o app principal ainda não tem código. Responda ao autor em português do Brasil.
Para trabalhar rápido e gastar menos tokens, siga `docs/claude-workflow.md`: modelo por tarefa, uma sessão por tarefa, subagentes `scout`/`runner` para leituras e builds.

**Próximos passos combinados com o autor:** `docs/backlog.md`. O 1º é a barra de faixa de XP; a pesquisa e a proposta já estão lá.

## Comandos

```powershell
cargo test --workspace                                   # testes (cargo-nextest ainda não instalado)
cargo clippy --workspace --all-targets -- -D warnings    # clippy pedantic (lints em Cargo.toml, nomes em clippy.toml)
cargo fmt --all --check
cargo run --release -p vibe-platform --example read_client_log -- --follow-secs 60   # lê o Client.txt real
cargo run --release -p kenp-overlay                      # o KenpOverlay (HUD + menu)
cargo run --release -p kenp-overlay -- --client-log <arquivo> --always-visible --progress-file <tmp.json> --settings-file <tmp2.json>   # testar sem o jogo (--open-menu abre o menu)
cargo run -p xtask -- dist [--sign]                      # ZIP da release em dist/ (precisa do build release; --sign lê MINISIGN_SECRET_KEY)
```

Release: subir a versão em `Cargo.toml` e enviar a tag `vX.Y.Z`; o `release.yml` testa, assina e publica (ADR-0008).

O HUD aparece só com o PoE2 em foco e só na campanha (fica escondido em hideout e mapas). Progresso e configurações ficam em `%APPDATA%\KenpOverlay\` (`progress.json`, `settings.json`). O menu abre com `Ctrl+Shift+O` (com o jogo em foco) ou pelo ícone na bandeja. Para conferir mudanças visuais, capture a tela; a fonte padrão do egui não tem "★" nem setas.

Crates:
- `crates/app`: o overlay (`session.rs` tem a lógica testável; `hud.rs` só desenha);
- `crates/core`: puro (parser do log, `GameState`, motor do guia);
- `crates/data`: carrega e valida `data/` e `guide/`;
- `crates/net`: toda a rede (ADR-0005), hoje só a verificação de versão e a atualização assinada (ADR-0008);
- `crates/platform`: localiza e lê o `Client.txt`; `win.rs` cuida do foco do jogo, dos atalhos e dos estilos da janela;
- `xtask`: imports de dados e empacotamento da release.

`spikes/` fica fora do workspace.

O guia da campanha é dado (`guide/act-N.json`). Antes de editá-lo, leia `guide/README.md`. `cargo test -p vibe-data` valida o guia, e `cargo run --release -p vibe-data --example replay_guide -- "<Client.txt>"` reproduz uma campanha real.

## Referências

`references/` contém dois projetos clonados **só para estudo**. Cada um tem seu CLAUDE.md, e os dois são licença MIT.
- `references/Exile-UI`: AutoHotkey, PoE1/PoE2. Destaques: comparação com o equipamento (`Iteminfo_GearParse`/`Compare`), tracker de campanha e dados `* 2.json`.
- `references/guia-do-exilado`: Angular + Electron, PoE2, pt-BR. Destaques: leitura do `Client.txt`, `GuideEngine`, price check (`electron/trade.cjs`) e as regras da GGG em `docs/POLITICAS_GGG.md`.

Não copie código nem texto de guia desses projetos. Dados derivados deles exigem manter o aviso MIT em `NOTICE.md` (ver ADR-0004).

## Architecture Context

This project uses the [SDD plugin](https://github.com/joestump/claude-plugin-sdd) for architecture governance.

- Architecture Decision Records are in `docs/adrs/`
- Specifications are in `docs/openspec/specs/`
- Product Requirements Documents are in `docs/prds/`

### qmd Dependency

O `qmd` **não** está instalado (decisão do autor em 2026-12-03). Por isso `/sdd:init`, `/sdd:prime`, `/sdd:check` e as outras skills que exigem qmd recusam rodar. Enquanto isso, ADRs e specs são escritos à mão neste formato:
- ADRs em MADR, com frontmatter `status`/`date`;
- specs com RFC 2119 e cenários WHEN/THEN.

Para habilitar as skills: `npm install -g @tobilu/qmd`. No primeiro uso ele baixa cerca de 2 GB de modelos.

### Governing Comments

When implementing code governed by ADRs or specs, leave comments referencing the governing artifacts:

```
// Governing: ADR-0001 (egui overlay), SPEC-0001 REQ "Leitura incremental do Client.txt"
```

### Workflow

1. **Decide**: `/sdd:adr` — record the architectural decision
2. **Specify**: `/sdd:spec` — formalize requirements with RFC 2119 language
3. **Plan**: `/sdd:plan` — break the spec into trackable issues
4. **Build**: `/sdd:work` — implement
5. **Review**: `/sdd:review` (or `pr-review-toolkit`) — spec-aware code review
6. **Validate**: `/sdd:check` and `/sdd:audit` to catch drift

## Regras inegociáveis

- **Política da GGG** (ADR-0002). Permitido: ler o `Client.txt`, ler a área de transferência por ação do jogador com o PoE2 em foco, e desenhar janelas próprias.
  - Proibido: ler ou escrever memória do jogo, injetar código, capturar a tela ou fazer OCR, e automatizar ações.
  - Cada tecla do jogador dispara no máximo **uma** ação no jogo.
- **Dados do jogo**: nunca inventados. A fonte é o poe2db ou dados derivados com licença.
- **Reprodutível** (ADR-0006):
  - toolchain fixada em `rust-toolchain.toml`;
  - `Cargo.lock` versionado;
  - builds com `--locked`;
  - `cargo clippy -- -D warnings`, `cargo fmt --check` e `cargo nextest` precisam passar.
