# 10. O receptor de verdade no lugar do servidor simulado

**Situação:** aceita, dezembro de 2026.

**Contexto.** Não haverá um servidor entre o site e a loja. O PPGS System ganhou um programa à parte,
o receptor, que recebe os pedidos e as reservas no PC da pizzaria e os deixa em uma pasta que o
sistema lê. O servidor simulado imitava algo que não vai existir, e testar contra uma imitação só
prova que a imitação funciona.

**Decisão.**

- *Um serviço tem nome, comando e dados próprios ou de outro.* O receptor é o projeto `ppgs-system`
  com outro comando e a mesma pasta de dados, como na loja. Não é um projeto à parte, porque o
  código é o mesmo.
- *Uma ligação pode levar a um serviço do ambiente*, por `"servico:porta"`. A escuta acha o
  container como já fazia para o navegador. Endereços continuam recusados.
- *A pasta de dados começa com os arquivos da descrição.* Sem eles a loja nasce fechada e sem
  WhatsApp, e o receptor não abre. O que o programa já mudou não é trocado.
- *Uma ligação diz como se sabe que o destino está pronto.* O receptor recusa tudo até o PPGS System
  publicar o cardápio. Os cenários esperam por isso antes do primeiro passo, inclusive os criados de
  uma requisição gravada, que têm um passo só.
- *O servidor simulado sai*, com as falhas que só existiam nele (pedido repetido e malformado). Agora
  elas se testam enviando o pedido assim.
- *A verificação contra robôs fica desligada* no ambiente, que não alcança a Cloudflare. O cenário
  `robo` a liga para provar que, sem resposta, nada entra.

**Alternativas.** Manter o simulado ao lado do real seria uma segunda leitura do contrato para
acompanhar. Subir o receptor dentro do container do PPGS System impediria de derrubar um sem o
outro, que é o que se quer testar.

**Consequências.** Os cenários cobrem as regras do receptor, e mudar uma delas pode exigir mudar um
cenário. Que a Cloudflare aprova uma pessoa, e que o túnel funciona, só se vê com a conta e o domínio
de verdade.
