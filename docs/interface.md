# Interface

As ideias vêm do PdfCraft: o documento dele é, aqui, o sandbox ou o projeto.

| PdfCraft | Aqui |
|---|---|
| Home | Início: projetos, sandboxes e o que falta configurar |
| Uma aba por documento | Uma aba por sandbox ou projeto, com o ícone do pior estado dentro dele |
| Barra de modos | Sandbox: Instâncias, Logs e Testes. Projeto: Execução, Git e Editor |
| "All tools" | Ações do que está aberto, desenhadas a partir de `catalogo.rs` |
| Páginas | Cartões de instância, ou o log |
| Painel direito | Detalhes da instância ou do projeto; no Git e no editor, a largura é toda do arquivo |
| Paleta (Ctrl+K) | Igual, com todos os comandos |

## Interação

- **Três caminhos para cada ação:** botão perto do objeto, painel de ações e paleta.
  Todos executam o mesmo comando.
- **Selecionar e agir.** Um clique no cartão seleciona, dois abrem o log. Os botões
  do cartão agem sobre ele sem seleção prévia.
- **Onde abrir.** O pop-up só aparece ao iniciar, com um workspace lembrado e a
  preferência em "Perguntar". Esc desiste de iniciar. A caixa "Lembrar" fica no fim, e
  a escolha sempre pode ser trocada no modo Execução. Reinícios nunca perguntam.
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
`linha_de_arquivo`, `aba`, `cartao`, `selo`, `busca`, `campo`, `campo_de_senha`, `caixa`,
`escolha`, `alerta`, `vazio`). Eles já trazem foco visível, nome acessível e motivo quando
desabilitados. Para um comando, prefira `Cena::botao` e
`Cena::icone`, que consultam a sessão.

## Atalhos

Vêm da tabela de comandos, e a paleta mostra todos. Enquanto se digita em um campo,
as teclas sem Ctrl são do texto, menos as de função.
