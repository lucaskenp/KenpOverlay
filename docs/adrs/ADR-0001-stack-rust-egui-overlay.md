---
# status: one of proposed | accepted | deprecated | superseded
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
governs: [SPEC-0005]
---

# ADR-0001: Overlay nativo em Rust com egui (renderer glow) em vez de webview

## Context and Problem Statement

O overlay precisa ficar desenhado por cima do PoE2 o tempo todo, responder a teclas sem atraso perceptível e gastar o mínimo de CPU/GPU, porque o jogo disputa os mesmos recursos. As duas referências usam AutoHotkey (Exile-UI) e Angular+Electron (Guia do Exilado). Que pilha em Rust entrega janelas transparentes, sempre no topo, que deixam o clique passar, com a menor latência e o menor consumo?

## Decision Drivers

* Latência de tecla até a janela visível: alvo < 50 ms (p95)
* Consumo em repouso: CPU ≈ 0 % e memória privada < 80 MB (era 60 MB; revisado após o spike) com o jogo aberto
* Janelas transparentes, sem borda, sempre no topo e com click-through no Windows 10/11
* Build reprodutível e binário único, sem runtime externo
* Interface simples o bastante para um projeto de uma pessoa

## Considered Options

* egui + eframe (winit + wgpu), modo imediato
* Tauri 2 (Rust + WebView2 + HTML/CSS)
* Slint (UI declarativa nativa)

## Decision Outcome

Chosen option: "egui + eframe (winit), com o renderer **glow** (OpenGL)". O spike abaixo mediu o wgpu com ~5× mais memória e sem ganho de latência. O motivo da escolha: é a opção com menor latência e consumo entre as que suportam janelas transparentes, sem borda e com click-through via winit (`with_transparent`, `with_decorations(false)`, `WindowLevel::AlwaysOnTop`, `set_cursor_hittest(false)`). Também mantém tudo em Rust, num único binário.

### Consequences

* Good, because o redesenho acontece só quando chega um evento (`request_repaint` sob demanda), o que deixa o consumo em repouso perto de zero
* Good, because estado e interface ficam no mesmo processo, sem IPC: tecla → handler → frame
* Good, because dá para testar a lógica sem janela; a UI só lê um `AppState`
* Bad, because o visual é menos rico que HTML/CSS, e tabelas e tooltips elaborados dão mais trabalho
* Bad, because várias janelas de overlay exigem viewports do egui (`show_viewport_immediate`), e o comportamento de foco precisa ser validado no Windows

### Confirmation

* Protótipo (spike) com uma janela transparente e click-through sobre o PoE2 em modo janela sem borda, medindo latência e consumo com Tracy e o Gerenciador de Tarefas
* Se o spike falhar nos drivers acima, reabrir este ADR com Tauri 2 como alternativa

### Resultado do spike (2026-12-03)

Código: `spikes/overlay-window` (eframe 0.38, windows 0.101, Rust 1.100, build release).

Ambiente:
* Windows 11, RTX 5060
* Bloco de Notas no papel do "jogo" (`--target-class Notepad`)
* Trocas de foco geradas abrindo janelas

| Medida | glow (OpenGL) | wgpu, DX12 | wgpu, auto | Meta |
|---|---|---|---|---|
| Latência evento de foco → frame, p95 | 2,4–2,9 ms | 2,5–3,8 ms | 1,9–2,5 ms | < 50 ms |
| CPU em 15 s parado, overlay visível | **0 ms** | 0–31 ms | 47 ms | ≈ 0 |
| Memória privada | **62–63 MB** (1ª execução: 116 MB) | 334–357 MB | 370–401 MB | < 60 MB |
| Working set | 67–68 MB | 95–133 MB | 156–208 MB | — |
| Frames desenhados | só nos eventos de foco | idem | idem | 0 parado |

Confirmado pelo próprio Windows, e não pelas flags do builder:
* `WS_EX_TOPMOST`, `WS_EX_LAYERED` e `WS_EX_TRANSPARENT` estão presentes.
* `WindowFromPoint` no centro do overlay devolve a janela de baixo, ou seja, o clique passa para o jogo.

Achados:
* **O `with_taskbar(false)` do winit não basta.** A janela fica com `WS_EX_APPWINDOW` e sem `WS_EX_TOOLWINDOW`, então aparece no Alt+Tab.
  * Aplicar os estilos na criação (`CreationContext`) não funciona: o winit sobrescreve quando mostra a janela.
  * Aplicar **depois de a janela aparecer** funciona: os estilos ficam `TOOLWINDOW` + `NOACTIVATE`, sem `APPWINDOW`, e continuam assim 8 s depois.
  * A versão final MUST reaplicar os estilos sempre que mudar a visibilidade ou o click-through da janela (ex.: modo de edição).
* **O renderer escolhido é o `glow`.** O wgpu custa ~270 MB a mais de memória privada sem ganho de latência perceptível, e ainda gasta CPU em repouso.
* A meta de 60 MB ficou no limite (62–63 MB de memória privada, quase toda do driver OpenGL da NVIDIA). Meta da SPEC-0005 revisada para < 80 MB (decisão do autor, 2026-12-03).

#### Com o PoE2 real (2026-12-03, Steam, glow, 120 s)

* A janela do jogo é reconhecida pela classe `POEWindowClass`, sem abrir o processo.
* 7 trocas de foco medidas, com latência p95 de **4,0 ms** do evento até o frame.
* Memória privada: **61,4 MB**. CPU: 438 ms em 100 s, contando a inicialização.
* Foram desenhados 18 frames no total, todos ligados às trocas de foco.
* Os estilos `TOPMOST` + `TRANSPARENT` + `TOOLWINDOW` + `NOACTIVATE` se mantiveram com o jogo aberto.

#### Bug visual encontrado pelo jogador e corrigido

* **Sintoma:** sobre o PoE2 aparecia só o contorno da janela. O painel, com o fundo e o texto, ficava invisível. As medições não pegaram isso; só a captura de tela mostrou.
* **Causa**, isolada por capturas comparando variações: o `with_mouse_passthrough(true)` do winit liga `WS_EX_LAYERED` sem chamar `SetLayeredWindowAttributes`, e assim o Windows não mostra o conteúdo desenhado pelo OpenGL. Não é culpa do glow nem dos estilos aplicados depois.
* **Correção:**
  * Não usar o click-through do winit. Aplicar `WS_EX_LAYERED` + `WS_EX_TRANSPARENT` manualmente, com `SetLayeredWindowAttributes(LWA_ALPHA, 255)`.
  * Remover a borda de 1 px do Windows 11 com `DwmSetWindowAttribute(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE)`.
* **Verificado** em captura sobre o PoE2 e sobre o Bloco de Notas: o painel fica legível, `click_through=true` e o contorno sumiu.
  * Sobra uma sombra leve do Windows na borda da janela. A versão final MUST dimensionar a janela ao tamanho do conteúdo.
* A fonte padrão do egui não tem "→". O texto da interface MUST evitar esse caractere ou embutir uma fonte que o tenha.
* **Lição:** toda mudança visual MUST ser conferida em captura de tela. Isso reforça o modo de snapshot da SPEC-0005.

Não verificado ainda:
* comportamento com o jogo em tela cheia **exclusiva**: overlays só funcionam em "janela sem borda", que precisa ser documentado ao jogador;
* escala de DPI acima de 100 %;
* vários monitores.

## Pros and Cons of the Options

### egui + eframe (winit + wgpu)

* Good, because tem a menor sobrecarga: sem navegador embutido, renderiza direto na GPU
* Good, because winit cobre transparência, posição sempre no topo e click-through
* Neutral, because o modo imediato redesenha a cena inteira; isso é barato em UIs pequenas
* Bad, because a tipografia e o layout são mais limitados

### Tauri 2

* Good, because HTML/CSS permite UI rica, e dá para reaproveitar o *estilo* do Guia do Exilado
* Good, because o backend em Rust continua sendo o núcleo
* Bad, because o WebView2 custa ~80–150 MB de RAM por janela e adiciona IPC entre JS e Rust em cada evento
* Bad, because janelas transparentes com click-through e várias webviews dão mais trabalho no Windows

### Slint

* Good, because é nativo, declarativo e leve
* Bad, because o suporte a janelas transparentes com click-through é menos maduro, e o ecossistema é menor
* Bad, because a licença (GPLv3, royalty-free ou comercial) exige atenção

## More Information

* Referência de comportamento das janelas (aparecem só com o PoE2 em foco): `references/guia-do-exilado/electron/main.cjs`, funções `create*Window()`
* Spec governada: SPEC-0005 (Shell do overlay)
