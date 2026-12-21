# Interface

As ideias vêm do PdfCraft: o documento dele é, aqui, o sandbox ou o projeto.

| PdfCraft | Aqui |
|---|---|
| Home | Início: projetos, ambientes, sandboxes e o que falta configurar |
| Uma aba por documento | Uma aba por sandbox, projeto ou ambiente, com o ícone do pior estado dentro dele |
| Barra de modos | Sandbox: Instâncias, Logs e Testes. Projeto: Execução, Git e Editor. Ambiente: Tráfego, Logs e Testes |
| "All tools" | Ações do que está aberto, desenhadas a partir de `catalogo.rs` |
| Páginas | Cartões de instância, ou o log |
| Painel direito | Detalhes da instância ou do projeto; no Git, no editor e no ambiente, a largura é toda do conteúdo |
| Paleta (Ctrl+K) | Igual, com todos os comandos |

## Interação

- **Três caminhos para cada ação:** botão perto do objeto, painel de ações e paleta.
  Todos executam o mesmo comando.
- **As ações do Git ficam recolhidas** no painel: um clique em "Git" as mostra ou esconde.
  Recolhidas, continuam nos atalhos e na paleta. Quem recolhe é o `catalogo.rs`.
- **Selecionar e agir.** Um clique no cartão seleciona, dois abrem o log. Os botões
  do cartão agem sobre ele sem seleção prévia.
- **Onde abrir.** O pop-up só aparece ao iniciar, com um workspace lembrado e a
  preferência em "Perguntar". Esc desiste de iniciar. A caixa "Lembrar" fica no fim, e
  a escolha sempre pode ser trocada no modo Execução. Reinícios nunca perguntam.
- **Um site** não tem janela: no lugar do workspace aparece "Abrir no navegador".
- **Tráfego.** A lista começa pelos pedidos, que é o que se procura; um clique filtra as
  requisições pelo código dele e mostra por onde passou. O que se repete o tempo todo (consultas
  vazias) fica escondido, com a contagem à vista. O resultado vai em número e em cor.
- **Fora do contrato** é um alerta na lista, ao lado do código da resposta: um 201 também pode não
  cumprir o combinado. Aberta, a requisição lista os campos.
- **Enviar, repetir e editar.** A resposta se abre sozinha no Tráfego, e a requisição diz que foi o
  gerenciador quem a fez.
- **Testes.** Cada cenário mostra os passos antes de rodar, o andamento enquanto roda e, se falhar, o
  passo e o motivo no próprio cartão. Um de cada vez; os outros dizem que estão na espera.
- **Onde rodar** só aparece com tudo parado, que é quando dá para mudar. Rodando, vira um selo.
- **Provocar uma falha** é uma escolha sempre visível, com a explicação em alerta enquanto vale:
  ninguém deve esquecer uma falha ligada.
- **Senha da chave SSH.** O pop-up vem da operação, não de um botão: aparece quando o
  remoto a exige. Com a senha certa, a mesma operação continua; com a errada, ele
  continua aberto e diz. Esc desiste só daquela operação.
- **O que apaga trabalho** (descartar, apagar branch não mesclada ou guardado, cancelar
  um merge) lista o que se perde e só aceita o botão, não Enter.
- **Commit sem mensagem** leva o cursor até a mensagem em vez de só reclamar.
- **Fechar a aba não para o que está rodando.** Só "Remover" apaga, e pede confirmação. Nesse
  diálogo, Enter não confirma.
- **Não salvo** aparece na aba (lápis), na lista e no cabeçalho, em texto. Fechar o
  arquivo ou sair do programa lista o que se perde e só aceita o botão, não Enter. Fechar a
  aba do projeto não perde nada.
- **Arquivo que mudou por fora:** sem nada por salvar, o texto o acompanha. Com algo por
  salvar, um alerta pergunta qual versão fica, e salvar espera a resposta.
- **Tab no texto** recua. Esc solta o teclado, e aí Tab volta a andar pela tela; o rodapé
  lembra disso.
- **Trabalho demorado** aparece no canto, com o passo atual. Enquanto isso, o
  sandbox ocupado recusa outros comandos e diz por quê; o resto continua livre.
- **Versão nova.** O convite para atualizar aparece sozinho uma vez por sessão, e nunca por
  cima de um diálogo ou de quem está escrevendo. A mesma janela oferece, mostra o progresso e
  explica a falha. No meio, só "Cancelar" a fecha. Com algo por salvar ou uma tarefa em
  andamento, o botão espera e diz o motivo.
- **Avisos:** sucesso some em seis segundos; erro fica.
- **Log:** rola junto com o fim enquanto você estiver no fim. Subiu, ele para; a
  tecla End retoma.

## Visual

- Tokens claro e escuro em `crates/ui/src/tema.rs`. O padrão segue o sistema.
- Inter na interface, JetBrains Mono em logs, caminhos e código. Corpo de 13 px, raio 6 em
  controles e 10 em cartões.
- Superfícies: faixa de abas cinza, barras e painéis brancos, área de trabalho cinza
  com cartões brancos.
- Um botão azul por cartão ou cabeçalho; os outros são de contorno.
- As cores do código são cinco, em `Tokens::sintaxe`, legíveis também sobre a seleção, a
  linha do cursor e o que a busca achou.
- Cada grupo de ações tem um matiz. Estado sempre tem ícone, texto e cor.
- Ícones Lucide em `recursos/icones`, pintados com a cor do tema. Um ícone novo
  entra na lista de `icones.rs` e em `ATRIBUICAO.md`.
- Passar o mouse leva 0,12 s; pressionar leva 0,06 s e desce o conteúdo 1 px.

## Componentes

Use os de `crates/ui/src/componentes.rs` (`botao`, `botao_de_icone`, `linha`,
`linha_que_abre`, `linha_de_arquivo`, `aba`, `cartao`, `selo`, `busca`, `campo`, `campo_de_senha`, `caixa`,
`escolha`, `opcao`, `alerta`, `progresso`, `vazio`). Eles já trazem foco visível, nome acessível e motivo quando
desabilitados. Para um comando, prefira `Cena::botao` e
`Cena::icone`, que consultam a sessão.

## Atalhos

Vêm da tabela de comandos, e a paleta mostra todos. Enquanto se digita em um campo,
as teclas sem Ctrl são do texto, menos as de função.

Ctrl+W fecha o que está na frente: no editor, o arquivo; sem arquivo na tela, a aba do
projeto ou sandbox. Ctrl+Shift+W fecha sempre a aba.
