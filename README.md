# PPGS Local Manager

Interface para rodar os seus projetos na própria máquina, editar os arquivos, cuidar do
Git deles, subir várias instâncias em ambientes isolados, ver o que passa entre projetos que
conversam e testar essa conversa.
Já vêm cadastrados o PPGS System e o PPGS Site, esperados em pastas ao lado desta.

## Começar

```sh
cargo run                      # a interface
cargo run -- --demonstracao    # a interface com tudo de mentira: Docker, processos, Git e arquivos
cargo run -p gerenciador-cli -- --help
```

Para usar no dia a dia, instale em `~/.local/bin/gerenciador`:

```sh
cargo run -p gerenciador-cli -- atualizar
```

Daí em diante, ele se atualiza sozinho. Quando o código desta pasta muda, com ou sem commit,
um pop-up pergunta se você quer atualizar. Se sim, ele compila mostrando o progresso, fecha e
abre de novo na versão nova. "Depois" deixa um botão no alto da janela. Se o código não
compilar, ele mostra o erro e a versão aberta continua. O `cargo run` não se atualiza.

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
- **Sites.** Um projeto com `local.porta` não tem janela própria: em vez do workspace,
  aparece "Abrir no navegador". O PPGS Site precisa de `npm ci` uma vez antes de rodar.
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

## Ver dois projetos conversando

Um **ambiente** roda projetos juntos, com dados só dele, e grava cada requisição entre eles. O que
já vem, "Pedidos do site", liga o PPGS Site ao receptor do PPGS System, o programa que recebe os
pedidos e as reservas na loja. Abra-o no início e clique em "Iniciar ambiente".

- **Onde rodar.** "Isolado", o padrão, põe cada projeto em um container, sem internet e sem janela;
  precisa do Docker. "Nesta máquina" abre as janelas dos programas. Só se muda com tudo parado.
- **Tráfego** mostra cada pedido e reserva que chegou, e cada requisição, com o que foi e o que
  voltou. As consultas ao cardápio ficam escondidas até você marcar a caixa.
- **Contrato.** Cada requisição é conferida com o combinado entre os dois lados. A que não cumpre
  ganha um alerta na lista e, aberta, diz qual campo falhou. O combinado são arquivos JSON Schema em
  `ambientes/pedidos-do-site/contratos/`.
- **Enviar requisição** fala com o receptor no lugar do site. Em uma já gravada, dá para
  repetir, editar e enviar, ou criar um teste.
- **Provocar uma falha** vale a partir da próxima requisição: receptor fora do ar, erro 500,
  demora ou resposta perdida.
- **Nada de verdade é tocado.** Os dados são só do ambiente, nenhuma impressora é encontrada e o
  loja de verdade não é alcançada. Senhas não são gravadas. Parar não apaga os dados: os de
  containers se apagam com `gerenciador-cli remover pedidos-do-site --sim`, e o resto fica em
  `~/.local/share/ppgs-local-manager/ambientes/`.
- **"Nesta máquina", o PPGS System ainda se anuncia na rede local**, como sempre faz ao abrir. Sem
  a chave da malha, nada sincroniza com as outras máquinas.
- **A loja do ambiente** fica aberta o dia todo, com um WhatsApp que não existe e sem a verificação
  contra robôs. Ela começa pelos arquivos de `ambientes/pedidos-do-site/dados/`; depois, muda-se na
  tela "Loja no site" do PPGS System.
- "Nesta máquina", o receptor usa o `.venv` do PPGS System: rode `uv sync` nele antes.
- Um projeto que já usa a mesma porta fora do ambiente precisa ser parado antes.

## Testar a conversa

A aba **Testes** do ambiente, ou `gerenciador-cli testar`, roda os cenários: cada um sobe os
programas em containers só dele, com dados vazios, faz os passos e confere o resultado. Pode rodar
com o ambiente aberto. Precisa do Docker.

| Cenário | O que confere |
|---|---|
| `caminho-feliz` | O pedido do site chega ao PPGS System com o que o cliente escreveu |
| `reserva` | A reserva entra na agenda, e o recibo que fica não tem os dados do cliente |
| `resposta-perdida` | Enviar de novo o mesmo pedido não faz outro |
| `preco-mudou` | Um total antigo é recusado com o valor certo, e nada entra sem o cliente aceitar |
| `entrega` | A taxa é a do bairro; sem ela, o pedido entra a confirmar; onde nunca se entrega, não entra |
| `pedido-malformado` | O que não é um pedido é recusado e não atrapalha os outros |
| `envios-demais` | O sexto envio do mesmo telefone em uma hora precisa esperar |
| `pagina-de-terceiros` | Outra página não consegue enviar pelo celular do cliente |
| `robo` | Sem o comprovante, ou sem a Cloudflare para confirmá-lo, nada entra |
| `sistema-fechado` | Com o PPGS System fechado, pedidos são recusados e reservas esperam por ele |
| `pc-desligado` | O PC desliga e volta sem perder nem repetir pedidos |

Para escrever outros, veja [docs/cenarios.md](docs/cenarios.md).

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
gerenciador-cli local abrir ppgs-site                     # no navegador
gerenciador-cli git estado ppgs-system
gerenciador-cli git preparar ppgs-system main.py
gerenciador-cli git commit ppgs-system -m "Mensagem"
gerenciador-cli arquivo buscar ppgs-system abrirMesa
gerenciador-cli arquivo salvar ppgs-system main.py --sim < novo.py

gerenciador-cli ambiente iniciar pedidos-do-site                     # ou com --na-maquina
gerenciador-cli ambiente trafego pedidos-do-site --seguir --detalhes
gerenciador-cli ambiente provocar pedidos-do-site resposta-perdida   # e "nenhuma" para voltar
gerenciador-cli ambiente enviar pedidos-do-site --de ppgs-site GET /api/loja
gerenciador-cli ambiente criar-teste pedidos-do-site NUMERO --nome "Pedido sem endereço"
gerenciador-cli ambiente parar pedidos-do-site

gerenciador-cli testar                                    # todos; termina com erro se um falhar
gerenciador-cli testar caminho-feliz --junit resultado.xml
```

`gerenciador-cli local --help`, `git --help`, `arquivo --help` e `ambiente --help` mostram todos.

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
| `execucao.ocultar` | Arquivos e pastas da `raiz` que a instância não deve ver; uma pasta aparece vazia, e o que se grava nela some ao parar |
| `limites.memoria_mb`, `limites.cpus` | Limites de cada instância |
| `local.comando`, `local.ambiente` | Como rodar direto na máquina; a seção é opcional |
| `local.porta` | Opcional: a porta em que ele atende, se for feito para o navegador. Em um ambiente isolado, `execucao.comando` precisa usar a mesma |
| `local.observar.extensoes` | Arquivos que, ao mudar, reiniciam o programa |
| `local.observar.ignorar` | O que não observar: um nome vale em qualquer pasta, um caminho só a partir da `raiz` |
| `antes_do_commit.rotulo`, `comando`, `incluir` | Opcional: o que rodar antes do commit, e o que pôr na fila depois |

Um sandbox não abre no navegador: serve para ver se o projeto sobe e ler o log dele. Para abrir um
site isolado, use um ambiente.

Inclua em `local.observar.ignorar` tudo o que o próprio programa grava: senão ele se
reinicia sozinho.

## Descrever um ambiente

Um `.toml` em `~/.config/ppgs-local-manager/ambientes/` (ou em `ambientes/`, neste
repositório). Exemplo completo: [ambientes/pedidos-do-site.toml](ambientes/pedidos-do-site.toml).

| Campo | O que é |
|---|---|
| `id`, `nome`, `descricao` | Como nos projetos |
| `servico.projeto` | Um projeto cadastrado; para rodar "Nesta máquina", precisa da seção `[local]` |
| `servico.nome` | Opcional: como ele se chama no ambiente. É o que permite rodar dois programas do mesmo projeto |
| `servico.comando` | Opcional: o que rodar no lugar do comando do projeto, em `isolado` e em `maquina` |
| `servico.dados_de` | Opcional: o serviço com quem divide a pasta de dados |
| `servico.ambiente` | Variáveis que se somam às do projeto |
| `ligacao.de`, `ligacao.para` | Quem pergunta e quem responde |
| `ligacao.porta` | Onde a escuta atende essa ligação |
| `ligacao.destino` | `"servico:porta"`, um serviço do ambiente, ou o número de uma porta desta máquina |
| `ligacao.pronto` | Opcional: o caminho que só responde 200 quando o destino está pronto. Os cenários esperam por ele |

Nas variáveis, `${escuta:receptor}` vira o endereço da ligação deste serviço para `receptor`,
`${segredo}` uma senha sorteada para o ambiente, e `${dados}` a pasta de dados do serviço nele.

Os arquivos em `<ambiente>/dados/<serviço>/`, ao lado da descrição, são postos na pasta de dados
quando ela ainda não os tem. Um que o programa já mudou fica como está.

## Desenvolver

```sh
cargo xtask ci         # formatação, clippy, testes, camadas e recursos
cargo test -p ppgs-ui capturas -- --ignored   # imagens das telas em target/capturas
```

As regras estão em [AGENTS.md](AGENTS.md).
