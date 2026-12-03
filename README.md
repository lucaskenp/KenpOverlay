# KenpOverlay

Overlay leve para **Path of Exile 2** (Windows), escrito em Rust, focado na progressão do personagem em tempo real.

> Em desenvolvimento. Ainda não há release para download.

## O que faz hoje

- **Guia da campanha ao vivo:** mostra o que fazer na área atual, em tarefas curtas, com as recompensas permanentes em
  destaque (pontos de passiva, resistências, Spirit, vida). Cobre os Atos 1 a 4 e os Interlúdios (patch 0.5).
- **Avança sozinho** conforme você troca de área, inclusive quando a rota é feita em outra ordem, e avisa quando uma
  recompensa permanente ficou para trás.
- **Aviso de nível** quando o personagem está abaixo do nível da próxima área.
- **Menu** (`Ctrl+Shift+O` ou pelo ícone na bandeja): passos opcionais, posição do HUD e atalhos configuráveis.
- **Leve:** cerca de 60 MB de memória, 0 % de CPU parado, e só redesenha quando algo muda.

Planejado: barra de faixa de XP, avaliação de itens contra o equipamento atual e consulta de preço no trade
(veja `docs/backlog.md`).

## Segurança e regras da GGG

O KenpOverlay **só** lê o arquivo de log `Client.txt` que o próprio jogo grava em disco e verifica qual janela está em
primeiro plano. Ele **não** lê a memória do jogo, não injeta código, não captura a tela e não automatiza ações. Os
atalhos só existem enquanto o PoE2 está em foco. Detalhes em `docs/adrs/ADR-0002-conformidade-politica-ggg.md`.

Use o jogo no modo **Janela sem borda** (*Windowed Fullscreen*): em tela cheia exclusiva nenhum overlay aparece.

## Compilar

Requisitos: Windows 10/11 e [Rust](https://rustup.rs/). A versão é fixada em `rust-toolchain.toml`.

```powershell
cargo run --release -p kenp-overlay
```

Testes e verificações:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Progresso e configurações ficam em `%APPDATA%\KenpOverlay\`.

## Organização

- `crates/core`: lógica pura (log, estado do personagem, motor do guia);
- `crates/data`: carrega e valida os dados e o guia;
- `crates/platform`: integração com o Windows;
- `crates/app`: o overlay.
- `guide/`: o guia da campanha, como dados. Veja `guide/README.md` para editar.
- `docs/`: decisões de arquitetura (ADRs), especificações e backlog.

## Licença e créditos

MIT (veja `LICENSE`). Parte dos dados de áreas deriva do [Exile-UI](https://github.com/Lailloken/Exile-UI) e do
[Guia do Exilado](https://github.com/zahduk/guia-do-exilado), ambos MIT; os avisos estão em `NOTICE.md`.

Path of Exile é marca da Grinding Gear Games. Este projeto não é afiliado nem endossado pela GGG.
