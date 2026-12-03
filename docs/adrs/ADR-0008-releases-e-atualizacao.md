---
status: proposed
date: 2026-12-03
decision-makers: [autor do projeto]
tier: quick
extends: [ADR-0005, ADR-0006]
governs: [SPEC-0006]
---

# ADR-0008: Releases no GitHub, aviso de versão nova e atualização assinada

## Context and Problem Statement

O autor joga com a versão estável enquanto a próxima é desenvolvida. Ele precisa saber quando há versão nova e trocar
de versão sem baixar e descompactar à mão. Atualizar um executável pela rede é a forma mais direta de distribuir malware
se a conta do GitHub ou o download forem comprometidos. Como entregar versões novas com segurança?

## Decision

* **Build no GitHub Actions** a cada tag `vX.Y.Z` (`.github/workflows/release.yml`), no `windows-latest`:
  * `fmt`, `clippy` e testes com `--locked` antes do build (ADR-0006);
  * a tag MUST ser igual à versão do `Cargo.toml`;
  * `cargo xtask dist` monta `KenpOverlay-vX.Y.Z-windows-x64.zip` (exe, `data/`, `guide/`, `LICENSE`, `NOTICE.md`),
    o `SHA256SUMS` e a assinatura `SHA256SUMS.minisig`.
* **Assinatura minisign (Ed25519).** A chave pública fica no código (`crates/net/src/update.pub`). A chave secreta fica
  só no segredo `MINISIGN_SECRET_KEY` do repositório e numa cópia de backup do autor, fora do repositório. Sem o
  segredo, o workflow falha: não existe release sem assinatura.
* **Verificação ao iniciar:** uma requisição a `api.github.com/repos/lucaskenp/KenpOverlay/releases/latest`, desligável
  no menu. Se a versão for maior que a do app, o menu e a bandeja avisam.
* **Atualização só por clique do jogador**, nunca silenciosa:
  1. baixa o ZIP, o `SHA256SUMS` e a assinatura (limite de 64 MiB);
  2. verifica a assinatura do `SHA256SUMS` e o SHA-256 do ZIP. Qualquer falha descarta tudo;
  3. extrai ao lado do exe; o exe em uso é renomeado para `.old`, o que o Windows permite;
  4. reinicia. A nova instância apaga o `.old` assim que o processo antigo termina.
* **Rede** (estende a lista fechada do ADR-0005): `api.github.com`, `github.com` e os hosts de download das releases
  (`objects.githubusercontent.com`, `release-assets.githubusercontent.com`). Os redirecionamentos são seguidos à mão e
  cada destino passa pela lista. O User-Agent é `KenpOverlay/<versão>`, sem dados do jogador.
* Toda a rede do app fica em `crates/net` (crate `vibe-net`), como o ADR-0005 pede. HTTP com `ureq` e TLS do Windows
  (`native-tls`/schannel), para não depender de compilador C no build.

## Alternatives

* **Só o SHA-256 da release, sem assinatura:** quem invadisse a conta trocaria o ZIP e o hash juntos. Descartado.
* **Assinatura de código do Windows (Authenticode):** exige certificado pago. Fica para depois; sem ela o SmartScreen
  avisa na primeira execução.
* **Atualizar em segundo plano:** contraria o pedido do autor (sempre confirmado). Descartado.

## Consequences

* Good, because uma conta do GitHub invadida não basta para distribuir um executável: falta a chave secreta
* Good, because progresso e configurações ficam em `%APPDATA%\KenpOverlay` e sobrevivem à troca
* Bad, because perder a chave secreta obriga a lançar uma versão com chave nova, instalada à mão uma vez
* Bad, because o app passa a fazer uma requisição de rede ao iniciar (desligável no menu)
