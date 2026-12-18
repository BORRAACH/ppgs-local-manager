# 5. Um editor próprio, sobre o campo de texto do egui

**Situação:** aceita, dezembro de 2026.

**Contexto.** Mudar uma linha do projeto ou resolver um conflito exigia sair do
gerenciador. O editor precisa seguir a mesma arquitetura e o mesmo visual, e não pode
perder o que se escreveu nem o que outro programa gravou.

**Decisão.**

- *Texto:* o `TextEdit` do egui, com um `layouter` para as cores e um `TextBuffer` nosso,
  que copia o texto só quando há edição, usa o recuo do arquivo no Tab e o repete no Enter.
  Cursor, seleção, desfazer e acessibilidade já vêm prontos. Page Up e Page Down são nossos.
- *Estado:* o texto digitado fica na `Sessao`. "Não salvo", o conflito com o disco e a
  pergunta ao sair são testados sem janela.
- *Cores:* um analisador pequeno em `sintaxe.rs`, para Python, QML/JS, JSON e TOML. Ele
  separa palavras, textos, valores, comentários e nomes, sem entender a linguagem.
- *Disco:* a lista vem do `git ls-files`. Ler e gravar seguem os links e recusam o que sai
  da pasta do projeto ou entra em `.git`. A gravação é por temporário e troca, mantém
  permissões e CRLF e só acontece se o arquivo ainda for o que se abriu.

**Alternativas.** O `syntect` não traz QML, a linguagem de metade do primeiro projeto, e
seria uma dependência grande. Embutir um editor de terminal não teria o visual nem a
acessibilidade do resto.

**Consequências.** O texto inteiro passa pelo egui a cada quadro: o maior arquivo do PPGS
System (2.640 linhas, 138 KB) leva uns 11 ms por tecla, mas um de 700 KB, perto de 60 ms.
Daí o limite de 1 MiB. Entre conferir o disco e gravar há um instante em que outro programa
ainda poderia escrever; para uma pessoa editando, é aceitável. Não há quebra de linha
automática, vários cursores nem completar código.
