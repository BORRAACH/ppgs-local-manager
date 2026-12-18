# Regras do projeto

Valem para pessoas e agentes. São as regras do
[PdfCraft](https://github.com/storytold/pdfcraft) adaptadas a este projeto. O porquê
da arquitetura está em [docs/arquitetura.md](docs/arquitetura.md), e o da interface
em [docs/interface.md](docs/interface.md).

Antes de entregar qualquer mudança: `cargo xtask ci`.

## Arquitetura

1. **As camadas só apontam para baixo.** `dominio` ← `aplicacao` ← `infra` e `ui` ←
   `apps`. `aplicacao` não conhece `infra`, e nada abaixo de `ui` conhece o egui.
   `cargo xtask camadas` confere.
2. **O estado só muda por comando ou evento.** Um painel empilha uma `Intencao`; a
   `Sessao` devolve `Efeito`s; o `Executor` os roda em threads e responde com
   `Evento`s. Nada de E/S em `dominio`, na `Sessao` ou no desenho de um quadro.
3. **Todo comando nasce em `crates/aplicacao/src/comandos.rs`.** Menu, atalho, paleta
   e botão saem dessa tabela, com a mesma regra de habilitação.
4. **O que a GUI faz, a CLI também faz**, pelas funções de `servicos.rs`. Um teste em
   `gerenciador-cli` falha se um comando de sandbox, instância, projeto, Git ou editor
   não tiver subcomando.

## Segurança

5. **Só tocamos no que é nosso.** Container e rede são sempre achados pelo rótulo
   `ppgs.gerenciador=1`, nunca só pelo nome. Um processo na máquina só é encerrado se
   o PID e a hora de início forem os que anotamos.
6. **Argumentos vão separados**, nunca por um shell.
7. **Os sandboxes não alteram o projeto:** o código é montado somente leitura. Só os
   comandos de Git e o editor o alteram, e só a pedido: nada é salvo sozinho, e salvar não
   passa por cima do que outro programa gravou. Nenhum envio é forçado.
8. **Isolado é o padrão.** Alcançar a internet ou a rede local é escolha explícita.
9. **Apagar dados pede confirmação**, na GUI e na CLI (`--sim`). Vale também para o
   que o Git não recupera: descartar alterações, apagar uma branch não mesclada,
   fechar um arquivo não salvo.

## Interface

10. **Cor, fonte e tamanho saem de `tema.rs`.** O `clippy.toml` proíbe criar cores
    fora dele.
11. **Nada parcial aparece como pronto.** O que é futuro tem
    `Disponibilidade::Planejado` e mostra "Em breve".
12. **Controle desabilitado explica o motivo**, pelo mouse, pelo teclado e para
    leitores de tela.
13. **Tudo funciona por teclado e tem nome acessível.** Contraste de 4,5:1 em texto;
    cor nunca é o único sinal.
14. **Erro fica na tela** até ser dispensado e diz o que fazer.
15. **Textos em português**, curtos, sem jargão do Docker quando há palavra comum.

## Código

16. Nomes, comentários e documentação em português. Comentário explica o porquê.
17. `unsafe` é proibido. Fora de testes, nada de `unwrap`, `expect`, `panic!` ou
    indexação que possa falhar.
18. **Testes verificam comportamento**, não constantes nem detalhes internos. A
    interface é testada pelos nomes acessíveis; o Docker, por um roteiro falso; o Git e os
    processos, de verdade, em pastas temporárias.
19. Dependência nova precisa de motivo. Arquivo de terceiros entra em
    [ATRIBUICAO.md](ATRIBUICAO.md) com licença e SHA-256.
