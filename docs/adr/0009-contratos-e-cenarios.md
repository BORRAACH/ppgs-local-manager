# 9. Contratos em JSON Schema e cenários em ambientes só deles

**Situação:** aceita, dezembro de 2026. As mensagens são outras desde a
[decisão 10](0010-o-receptor-de-verdade-nos-ambientes.md); o resto vale.

**Contexto.** O site e o PPGS System são feitos à parte e só se encontram nas mensagens. Um campo
que falta só aparece quando um pedido se perde. Era preciso dizer o que foi combinado, acusar quem
não cumpre, e repetir situações (servidor fora do ar, pedido malformado) sem refazê-las à mão.

**Decisão.**

- *Um contrato é um JSON Schema por mensagem*, ao lado da descrição do ambiente. O formato é
  conhecido e pode ser levado para os dois projetos depois.
- *Lemos só a parte do JSON Schema que usamos*, em `dominio/contrato.rs`. Uma palavra que não
  conhecemos impede a carga do arquivo, em vez de ser ignorada: o contrato pareceria conferir o que
  não confere. `$ref` só cita outro arquivo da mesma pasta.
- *O domínio passa a usar `serde_json` e `regex-lite`*: o conteúdo de uma mensagem é JSON, e o
  formato do código do pedido é uma expressão regular. As duas são puras, sem E/S. A `regex-lite` é
  a versão pequena da `regex`.
- *Uma requisição avulsa passa pela escuta*, como se fosse do programa: é gravada, conferida e
  sujeita à falha ligada. Um cabeçalho a marca, e a escuta o tira antes de repassar.
- *Cada cenário roda em containers só dele*, de nome `cenario-<nome>`, com dados vazios. Pode rodar
  com o mesmo ambiente aberto. Ao falhar, fica parado para se investigar.
- *Um executor só*, em `aplicacao/cenarios.rs`, para a tela e para a linha de comando.

**Alternativas.** A crate `jsonschema` traz dezenas de dependências para o que cabe em um arquivo.
Testes em Python ou JavaScript exigiriam saber subir e limpar os containers em outro lugar. Um
navegador automático testaria também o formulário do site, mas isso é teste do site, e não da
conversa.

**Consequências.** O contrato foi tirado do código dos dois lados e precisa acompanhá-lo: quando um
muda, o Tráfego e os cenários acusam. Cada cenário leva alguns segundos para subir, mais a espera
pela consulta do PPGS System, que é de quinze em quinze segundos.
