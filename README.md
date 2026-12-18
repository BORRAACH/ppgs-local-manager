# PPGS Local Manager

Interface para rodar os seus projetos na própria máquina, editar os arquivos, cuidar do
Git deles e subir várias instâncias em ambientes isolados. Em breve, também cenários de teste. O
primeiro projeto cadastrado é o PPGS System.

## Começar

```sh
cargo run                      # a interface
cargo run -- --demonstracao    # a interface com tudo de mentira: Docker, processos, Git e arquivos
cargo run -p gerenciador-cli -- --help
```

Os sandboxes usam o Docker. No Arch:

```sh
sudo pacman -S docker docker-buildx
sudo systemctl enable --now docker.socket
sudo usermod -aG docker $USER   # depois, saia e entre de novo na sessão
```

Quem está no grupo `docker` tem, na prática, acesso de root à máquina.

## Rodar o projeto na máquina

"Abrir projeto", no início, abre uma aba com três modos.

**Execução** inicia o programa direto do checkout, com os dados de verdade dele.

- **Workspace.** O gerenciador anota em que workspace do Hyprland a janela está. Ao
  iniciar de novo, pergunta se deve abri-la lá. "Lembrar minha escolha" faz a pergunta
  não aparecer mais; dá para mudar de ideia em "Ao iniciar, abrir no". Fora do
  Hyprland, o programa abre normalmente, sem pergunta.
- **Reinício automático.** Quando um arquivo observado muda, o programa reinicia no
  mesmo workspace. Se ele cair, espera a próxima mudança. Se você fechar a janela, ele
  não volta. Cinco reinícios em um minuto suspendem o automático.
- **Fechar o gerenciador não encerra o programa**; ao abrir, ele é reencontrado. Mas,
  com o gerenciador fechado, nada reinicia sozinho e as mudanças de workspace não são
  vistas.
- Um programa aberto por fora (terminal, `dev_watch.py`) não é reconhecido nem parado.

**Git** mostra a fila, a diferença de cada arquivo, as branches, o histórico e as
alterações guardadas (*stash*). Puxar só avança (`--ff-only`), e enviar nunca força. O
que apaga trabalho pede confirmação. Conflitos se resolvem no modo Editor. O acesso ao
remoto usa a sua chave SSH. Se ela tem senha, um pop-up a pede e a operação continua
sozinha; a senha não é gravada, e a chave fica destrancada em um agente SSH até o
gerenciador fechar (ou no seu agente, se você já usa um). Na linha de comando, o `ssh`
pergunta no próprio terminal.

**Editor** abre e cria arquivos do projeto, vários ao mesmo tempo, em abas.

- **A lista** mostra o que o Git conhece e os arquivos novos, sem o que o `.gitignore`
  esconde. Ctrl+O filtra pelo nome.
- **Cores** para Python, QML, JavaScript, JSON e TOML. Localizar e substituir (Ctrl+F), ir
  para linha (Ctrl+J) e buscar no projeto todo (Ctrl+Shift+F), que procura no que está salvo.
- **Só Ctrl+S grava.** Com o reinício automático ligado, salvar um arquivo observado
  reinicia o programa.
- **Se outro programa mudar o arquivo,** nada se perde: o gerenciador pergunta qual versão
  fica.
- Não abre binários, textos que não são UTF-8 nem arquivos de mais de 1 MiB: oferece o
  programa do sistema. Renomear e apagar ficam para fora dele.

## O que um sandbox garante

- Cada instância tem a própria pasta de dados, em
  `~/.local/share/ppgs-local-manager/sandboxes/<sandbox>/<instancia>`.
- O código do projeto é montado **somente leitura**. Mudou o código? Basta
  reiniciar a instância.
- As instâncias de um sandbox se enxergam, mas não alcançam a internet nem a rede
  local, a menos que você escolha "Com internet".
- Fechar o gerenciador não para nada; ao abrir, ele reencontra o que está rodando.
- Remover um sandbox apaga os containers, a rede e os dados dele, e só dele.

## Pela linha de comando

```sh
gerenciador-cli subir ppgs-system --instancias 3
gerenciador-cli listar --json
gerenciador-cli logs ppgs-system-1/maquina-a --seguir
gerenciador-cli parar ppgs-system-1
gerenciador-cli remover ppgs-system-1 --sim

gerenciador-cli local iniciar ppgs-system --no-anterior   # no workspace de antes
gerenciador-cli local vigiar ppgs-system                  # reinicia a cada mudança
gerenciador-cli git estado ppgs-system
gerenciador-cli git preparar ppgs-system main.py
gerenciador-cli git commit ppgs-system -m "Mensagem"
gerenciador-cli arquivo buscar ppgs-system abrirMesa
gerenciador-cli arquivo salvar ppgs-system main.py --sim < novo.py
```

`gerenciador-cli local --help`, `git --help` e `arquivo --help` mostram todos.

## Cadastrar um projeto

Crie uma pasta com um `projeto.toml` em `~/.config/ppgs-local-manager/projetos/` (ou em
`projetos/`, neste repositório). Exemplo completo:
[projetos/ppgs-system/projeto.toml](projetos/ppgs-system/projeto.toml).

| Campo | O que é |
|---|---|
| `id` | Nome curto: minúsculas, dígitos e hífen |
| `nome`, `descricao` | O que aparece na tela (`descricao` é opcional) |
| `raiz` | A pasta do código; relativa ao `projeto.toml` ou absoluta |
| `imagem.dockerfile` | Dockerfile só com as dependências; o contexto do build é a `raiz` |
| `imagem.dependencias` | Arquivos da `raiz` que, ao mudar, refazem a imagem |
| `execucao.comando` | O programa e seus argumentos, em lista |
| `execucao.pasta_codigo`, `pasta_dados` | Onde montar cada coisa (`/app` e `/dados`) |
| `execucao.ambiente` | Variáveis de ambiente |
| `execucao.ocultar` | Arquivos e pastas da `raiz` que a instância não deve ver |
| `limites.memoria_mb`, `limites.cpus` | Limites de cada instância |
| `local.comando`, `local.ambiente` | Como rodar direto na máquina; a seção é opcional |
| `local.observar.extensoes` | Arquivos que, ao mudar, reiniciam o programa |
| `local.observar.ignorar` | O que não observar: um nome vale em qualquer pasta, um caminho só a partir da `raiz` |
| `antes_do_commit.rotulo`, `comando`, `incluir` | Opcional: o que rodar antes do commit, e o que pôr na fila depois |

Inclua em `local.observar.ignorar` tudo o que o próprio programa grava: senão ele se
reinicia sozinho.

## Desenvolver

```sh
cargo xtask ci         # formatação, clippy, testes, camadas e recursos
cargo test -p ppgs-ui capturas -- --ignored   # imagens das telas em target/capturas
```

As regras estão em [AGENTS.md](AGENTS.md).
