# 4. Processos, Hyprland e Git pela linha de comando

**Situação:** aceita, dezembro de 2026.

**Contexto.** O gerenciador passa a rodar o projeto direto na máquina, lembrar em que
workspace a janela estava e cuidar do Git do checkout. Nada disso pode exigir mudanças
no projeto gerenciado, e o programa deve sobreviver ao gerenciador.

**Decisão.**

- *Processo:* roda em um grupo próprio, com a saída em arquivo. Um `estado.json` anota
  o PID, a hora de início em `/proc/<pid>/stat` e o boot; só o processo que confere nos
  três é dado como nosso. Os sinais usam `rustix`, que já vinha com o eframe, para não
  precisar de `unsafe`.
- *Janela:* o `hyprctl` diz as janelas do PID e as move sem trocar o workspace ativo. A
  sintaxe é a da configuração em Lua; se ela falhar, tenta-se a antiga.
- *Arquivos:* varredura a cada meio segundo, como fazia o `dev_watch.py`, e não inotify:
  são poucos arquivos, e assim não há dependência nova nem limite de *watches*.
- *Git:* o comando `git`, como o Docker no ADR 0002. Usa a configuração, os *hooks* e a
  chave SSH do usuário sem código nosso. Os argumentos vão separados, os caminhos entre
  NULs, e o Git nunca pergunta nada.
- *Chave SSH com senha:* só se pede a senha da chave que o servidor disse aceitar
  (`ssh -v`), nunca a de uma que não serviria. Ela vai por um pipe ao `ssh-add`, que a
  guarda no agente do usuário ou em um nosso. O nosso acompanha um `cat` cuja entrada o
  gerenciador segura: se ele fechar ou cair, o agente termina em alguns segundos. A
  senha não passa por disco, argumentos nem ambiente.

**Alternativas.** `libgit2`/`gitoxide` não seguem toda a configuração de SSH e os
*hooks* do usuário. Um processo `systemd --user` resolveria a sobrevivência, mas
esconderia o log e dependeria da sessão ter as variáveis do Wayland.

**Consequências.** Só quem iniciou o processo sabe o código de saída: depois de
reabrir o gerenciador, uma queda aparece como "Parado". Fora do Hyprland, a parte do
workspace não existe. A janela pode piscar no workspace atual antes de ser movida.
