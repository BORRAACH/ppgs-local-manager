# Arquitetura

Um **monólito modular em camadas**, com *ports & adapters* e fluxo de dados em um só
sentido. É o modelo do PdfCraft, reduzido ao tamanho deste projeto.

```text
apps/gerenciador (GUI)   apps/gerenciador-cli     ligam os adaptadores
        │                        │
     crates/ui (egui)            │
        └──────────┬─────────────┘
          crates/aplicacao   ◄──  crates/infra    portas │ Docker, processos,
                   │                                     │ Hyprland, Git, arquivos, TOML
                   │
          crates/dominio                          tipos e regras, sem E/S
```

## O fluxo

```text
clique ou tecla → Intencao → Sessao::executar → Efeito
                                                  │  Executor, em uma thread
      tela  ←  Sessao  ←  Sessao::aplicar  ←  Evento
```

A `Sessao` guarda todo o estado e não faz E/S, então cada situação (uma falha no
meio da criação, uma instância que cai, um container removido por fora) é testada
sem Docker e sem janela. O desenho nunca espera pelo Docker nem pelo Git.

Um **supervisor** por projeto com `[local]` olha o processo, a janela e os arquivos a
cada meio segundo e só manda um evento quando algo muda. É ele que reencontra o que já
rodava. Quem decide o que fazer, como reiniciar ou não, é a `Sessao`.

O texto em edição também mora na `Sessao`, e não no campo da tela: é por ele que se sabe
o que falta salvar, o que mudou por fora e o que perguntar ao sair. Salvar relê o arquivo
na hora e recusa se ele não for mais o que se abriu.

## Padrões e o que cada um resolve

| Padrão | Onde | Por quê |
|---|---|---|
| Ports & Adapters | `aplicacao/portas.rs`, `infra/` | Trocar o Docker por outro motor; testar com `MotorFalso` e `falsos.rs` |
| Command, com registro | `aplicacao/comandos.rs` | Uma regra só para menu, atalho, paleta, botão e CLI |
| Fluxo unidirecional (Elm) | `sessao.rs`, `executor.rs` | Estado previsível e interface que não trava |
| Máquina de estados | `dominio/instancia.rs` | Impede parar o que já parou ou perder uma queda |
| Observer por canal | `Executor` e `request_repaint` | Logs e eventos chegam sem a tela ficar perguntando |
| Reconciliação | `Sessao::reconciliar` | O Docker, o `/proc` e o Git são a verdade: reabrir reencontra o que roda |
| Repository | `RepositorioDeProjetos`, `…DePreferencias` | O formato em disco pode mudar sozinho |
| Composition root | `apps/*/main.rs` | Os adaptadores são escolhidos em um lugar só |

## O que evitamos

- **Microsserviços:** é um programa local de uma pessoa.
- **Event sourcing e CQRS:** o Docker já guarda o estado; um segundo histórico só
  traria divergência.
- **Framework de injeção de dependência:** passar os adaptadores no `main` basta.
- **Tokio:** são poucas tarefas simultâneas, e threads com canais são mais simples.

## Onde mexer

| Para… | Comece em |
|---|---|
| Criar um comando | `comandos.rs`, depois `Sessao::motivo_para` e `executar`, e a CLI |
| Pô-lo no painel esquerdo | `catalogo.rs` |
| Criar uma tela | `ui/src/telas/` e o `Modo` em `app.rs` |
| Outro motor de sandbox | Implementar `MotorDeSandbox` em `infra` |
| Outro gerenciador de janelas | Implementar `Janelas` em `infra` |
| Uma operação de Git | `OperacaoGit` em `dominio`, `infra/src/git.rs` e a CLI |
| Colorir outra linguagem | `ui/src/sintaxe.rs` |
| Outro software | Só um `projeto.toml`, sem código |

As decisões registradas estão em [adr/](adr/).
