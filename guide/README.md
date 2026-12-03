# Guia da campanha: como editar

O guia é só dados. O código não conhece atos, áreas nem patches. Toda mudança de patch, mapa ou missão é feita
nestes arquivos, e o teste `cargo test -p vibe-data` diz exatamente o que ficou quebrado.

## Arquivos

| Arquivo | O que é | Como muda |
|---|---|---|
| `data/areas.json` | Todas as áreas do jogo: ID, ato, nome, nível e se é cidade | **Gerado**: `cargo run -p xtask -- import-areas --patch X`. Não edite à mão |
| `guide/act-N.json` | Um arquivo por ato ou interlúdio, com os passos em ordem | Editado à mão |
| `NOTICE.md` | Origem e licença dos dados | Atualize se mudar a fonte |

## Formato de um arquivo de ato

```json
{
  "act": 1,
  "order": 10,
  "patch": "0.5",
  "status": "draft: de onde vieram os fatos e o que falta conferir",
  "steps": [
    {
      "id": "a1-clearfell",
      "area": "g1_2",
      "tags": [],
      "tasks": [
        { "pt": "Vá para o norte e derrote Beira of the Rotten Pack", "en": "Go north and defeat Beira of the Rotten Pack",
          "reward": { "kind": "resistance", "element": "cold", "value": 10, "source": "Beira of the Rotten Pack" } },
        { "pt": "Fale com Renly", "en": "Talk to Renly", "reward": { "kind": "item", "name": "Uncut Support Gem" } },
        { "pt": "Mysterious Campsite: baú Abandoned Stash", "en": "Mysterious Campsite: Abandoned Stash chest", "optional": true }
      ]
    }
  ]
}
```

- **`act`**: número do ato. Toda área do passo precisa ser desse ato, exceto com `"allow_other_act": true`.
- **`order`** (opcional): posição do arquivo na rota. Se omitido, vale `act × 10`. Os interlúdios usam 50, 51 e 52;
  para mudar a ordem, basta trocar os números.
- **`patch`**: precisa ser igual ao `patch` de `data/areas.json`. Isso evita misturar um guia da 0.5 com dados da 1.0.
- **`id`**: **nunca mude depois de publicado.** O progresso do jogador é salvo por ele. Para tirar um passo, apague-o.
  Para refazer um passo, crie outro com um ID novo.
- **`area`**: um ID (`"g2_4_1"`) ou uma lista (`["g4_8a", "g4_8b"]`), quando o jogo usa mais de um ID para o mesmo
  lugar ou um patch renomeou a área. O guia avança quando o jogador entra em qualquer uma delas.
- **`tags`**:
  - `optional`: escondido por padrão. Um passo com recompensa nunca fica escondido.
  - `league_start`: só aparece em início de liga.
  - `important`: sempre aparece, com destaque.
- **`tasks`**: a lista do que fazer no passo, **uma ação curta por linha** ("Fale com Renly", "Derrote X"). O HUD
  mostra cada tarefa numa linha e a recompensa logo abaixo, com um ícone. Evite frases longas: se precisar de "e
  depois", crie outra tarefa.
  - `optional: true`: a tarefa só aparece com "mostrar opcionais" ligado no menu.
  - `reward` (opcional), campo `kind`:
    - `passive_points`, `spirit`, `max_life`, `max_life_percent`, `max_mana_percent` (precisam de `value`);
    - `resistance` (precisa de `element`: `fire`, `cold`, `lightning` ou `chaos`, e de `value`);
    - `unlock` e `choice` (precisam de `name`);
    - `item` (precisa de `name`): gema, anel, moeda. Aparece no HUD, mas **não** conta como recompensa permanente.

    `source` (o chefe, item ou NPC, em inglês) é opcional, porque a tarefa geralmente já diz quem dá.
  - Um passo é "importante" (sempre visível e avisado se for pulado) quando tem a tag `important` ou alguma recompensa
    que não seja `item`.

  `source` é sempre obrigatório: o chefe, item ou NPC, com o nome do jogo em inglês.

## Tarefas comuns

- **Adicionar um mapa ou área nova no meio de um ato:** insira um passo na posição certa. Se a área ainda não existe
  em `data/areas.json`, atualize a referência e rode o import.
- **Remover uma missão:** apague a tarefa (ou o passo inteiro, se não sobrar nenhuma).
- **Mudar uma recompensa:** edite o `reward` da tarefa.
- **Novo ato (ex.: Atos 5 e 6 da 1.0):** crie `guide/act-N.json` com o `order` desejado.
- **Novo patch:**
  1. Rode `cargo run -p xtask -- import-areas --patch 1.0`.
  2. Troque `"patch"` em todos os arquivos.
  3. Rode `cargo test -p vibe-data` e corrija cada problema listado (arquivo e passo).

## Como o guia acompanha o jogador

- Ao entrar numa área, o guia procura essa área **até 8 passos à frente** e pula para lá. Ele nunca volta sozinho.
- **Cidades** só avançam quando são o próximo passo. Visitar a cidade para comprar não pula nada.
- Um passo **com recompensa** que foi pulado aparece como "perdido". O aviso some se o jogador entrar naquela área
  depois.
- Ao morrer, a próxima área é só o renascimento e é ignorada.
- Avançar ou voltar manualmente tem prioridade sobre o automático por 2 s.
- Para conferir o guia contra uma campanha real gravada no seu `Client.txt`:
  `cargo run --release -p vibe-data --example replay_guide -- "<caminho do Client.txt>"`

## Regras de conteúdo

- Os textos são **autorais**. Use guias de terceiros só para conferir **fatos** (rota, chefes, recompensas) e cite
  a fonte no `status`. Nunca copie frases.
- Nomes do jogo (áreas, chefes, itens) ficam como no jogo, em inglês.
- Quando duas fontes divergirem, registre a divergência no `status` do arquivo.
