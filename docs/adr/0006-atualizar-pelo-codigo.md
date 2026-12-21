# 6. O gerenciador se atualiza a partir do próprio código

**Situação:** aceita, dezembro de 2026.

**Contexto.** O ícone do sistema abria uma cópia que envelhecia, e compilar antes de abrir
fazia esperar sem perguntar. O [craft-launcher](https://github.com/storytold/craft-launcher)
resolve bem o mesmo problema para versões publicadas: convida uma vez, mostra o progresso,
confere, troca o executável e reabre. Aqui não há versões publicadas, só a pasta do projeto.

**Decisão.** O mesmo mecanismo, escrito aqui, com a compilação no lugar do download.

- *Versão:* um resumo do conteúdo do que entra no executável, gravado nele ao compilar pela
  variável `PPGS_VERSAO`. Mudar a documentação ou um teste não é versão nova; mudar e
  desfazer, também não. Sem a variável (`cargo run`), a cópia não se atualiza.
- *Compilar:* `cargo build --release --locked`, na pasta `target` do projeto. Desistir encerra
  o cargo e os compiladores.
- *Progresso:* 20% seguem a contagem do próprio cargo. O resto é a montagem final, que leva
  quase todo o tempo e não informa nada: ali a barra é uma estimativa pelo tempo da última vez,
  e para em 98% até terminar.
- *Trocar:* o executável novo precisa responder `--version` com a versão esperada. Só então
  substitui o instalado, de uma vez. O que está aberto continua funcionando.
- *Reabrir:* só com tudo salvo e sem tarefas. A janela fecha, e o `main` abre a nova em outro
  processo, para as duas não disputarem os mesmos arquivos.

**Alternativas.** Comparar datas de arquivos, como o cargo, oferece atualização depois de
qualquer `git checkout`. Comparar commits ignoraria o que ainda não foi commitado.

**Consequências.** Atualizar exige o Rust e a pasta do projeto no lugar. O que aparece como
"versão nova" pode ser um trabalho pela metade: se não compilar, nada muda.
